package com.tomicooler.tata.app.sms

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Telephony
import android.telephony.PhoneNumberUtils
import android.telephony.TelephonyManager
import android.util.Log
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ProcessLifecycleOwner
import com.tomicooler.tata.app.TataApplication
import com.tomicooler.tata.app.data.BeaconDbClient
import com.tomicooler.tata.app.data.NotificationHelper
import com.tomicooler.tata.app.protocol.TataProtocol
import com.tomicooler.tata.proto.ProtectorEvent
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

class SmsReceiver : BroadcastReceiver() {

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Telephony.Sms.Intents.SMS_RECEIVED_ACTION) {
            return
        }

        val messages = Telephony.Sms.Intents.getMessagesFromIntent(intent)
        if (messages.isNullOrEmpty()) return

        // Group multipart segments by sender so split $Tata/... messages reassemble cleanly.
        val combinedBySender = linkedMapOf<String, StringBuilder>()
        for (sms in messages) {
            val sender = sms.displayOriginatingAddress ?: continue
            val body = sms.displayMessageBody ?: continue
            combinedBySender.getOrPut(sender) { StringBuilder() }.append(body)
        }
        if (combinedBySender.isEmpty()) return

        val pendingResult = goAsync()
        val app = context.applicationContext as TataApplication
        val prefs = app.container.preferences

        CoroutineScope(Dispatchers.IO).launch {
            try {
                val devices = prefs.current().devices
                if (devices.isEmpty()) return@launch

                for ((sender, bodyBuilder) in combinedBySender) {
                    val device = devices.firstOrNull {
                        it.pairPhoneNumber.isNotBlank() &&
                            numbersMatch(context, it.pairPhoneNumber, sender)
                    } ?: continue
                    val rawBody = bodyBuilder.toString()
                    Log.d(TAG, "Received SMS for '${device.name}' (${rawBody.length} chars): $rawBody")
                    val event = TataProtocol.decodeEvent(rawBody)
                    if (event == null) {
                        Log.w(TAG, "Ignoring undecodable SMS for '${device.name}': $rawBody")
                        continue
                    }
                    when (event.payloadCase) {
                        ProtectorEvent.PayloadCase.STATUS -> {
                            prefs.applyStatusUpdate(device.id, event.status)
                            if (event.status.cellTowersList.isNotEmpty()) {
                                val resolved = withTimeoutOrNull(6_000L) {
                                    BeaconDbClient.geolocate(event.status.cellTowersList)
                                }
                                val battery = when {
                                    event.status.hasBattery() -> event.status.battery
                                    event.status.hasCarLocation() -> event.status.carLocation.battery
                                    else -> null
                                }
                                if (resolved != null) {
                                    prefs.applyCellLocation(
                                        deviceId = device.id,
                                        location = resolved,
                                        battery = battery,
                                    )
                                } else {
                                    val summary = BeaconDbClient.formatCellSummary(
                                        event.status.cellTowersList,
                                    )
                                    prefs.setPendingMessage(
                                        device.id,
                                        "No GPS fix · Cells: $summary",
                                    )
                                }
                            }
                            if (!isAppInForeground()) {
                                NotificationHelper.showStatusNotification(
                                    context = context,
                                    deviceId = device.id,
                                    deviceName = device.name,
                                    eventType = event.status.eventType,
                                )
                            }
                        }

                        ProtectorEvent.PayloadCase.CONFIG -> {
                            prefs.applyDeviceConfig(device.id, event.config)
                        }

                        ProtectorEvent.PayloadCase.CONFIG_ERROR -> {
                            prefs.applyConfigError(device.id, event.configError)
                        }

                        ProtectorEvent.PayloadCase.PAYLOAD_NOT_SET, null -> Unit
                    }
                }
            } catch (t: Throwable) {
                // Keep BroadcastReceiver resilient so a malformed intent or OEM telephony quirk
                // never crashes the process or skips pendingResult.finish().
                Log.w(TAG, "Failed to process incoming SMS", t)
            } finally {
                pendingResult.finish()
            }
        }
    }

    private fun numbersMatch(context: Context, expected: String, actual: String): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val tm = context.getSystemService(TelephonyManager::class.java)
            val countryIso = tm?.simCountryIso?.takeIf { it.isNotBlank() }
                ?: tm?.networkCountryIso?.takeIf { it.isNotBlank() }
                ?: context.resources.configuration.locales[0].country.ifBlank { "US" }
            PhoneNumberUtils.areSamePhoneNumber(expected, actual, countryIso.uppercase())
        } else {
            @Suppress("DEPRECATION")
            PhoneNumberUtils.compare(expected, actual)
        }
    }

    private fun isAppInForeground(): Boolean =
        ProcessLifecycleOwner.get().lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)

    private companion object {
        const val TAG = "TataSmsReceiver"
    }
}

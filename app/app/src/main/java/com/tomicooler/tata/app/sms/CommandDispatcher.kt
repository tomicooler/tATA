package com.tomicooler.tata.app.sms

import android.util.Log
import com.tomicooler.tata.app.data.DeviceState
import com.tomicooler.tata.app.data.PendingConfigChange
import com.tomicooler.tata.app.data.TataPreferences
import com.tomicooler.tata.app.protocol.TataProtocol
import com.tomicooler.tata.proto.ConfigUpdate

class CommandDispatcher(
    private val preferences: TataPreferences,
    private val smsSender: SmsSender,
) {
    suspend fun requestRefresh(deviceId: String): Boolean {
        val device = findDevice(deviceId) ?: return false
        Log.d(TAG, "Action: refresh location (device='${device.name}')")
        val body = TataProtocol.encodeCommand(TataProtocol.refreshCommand(device.smsPassword))
        val sent = smsSender.sendSms(device.pairPhoneNumber, body)
        if (sent) preferences.setPendingMessage(device.id, "Waiting for location update…")
        return sent
    }

    suspend fun requestCall(deviceId: String): Boolean {
        val device = findDevice(deviceId) ?: return false
        Log.d(TAG, "Action: call back (device='${device.name}')")
        val body = TataProtocol.encodeCommand(TataProtocol.callCommand(device.smsPassword))
        val sent = smsSender.sendSms(device.pairPhoneNumber, body)
        if (sent) preferences.setPendingMessage(device.id, "Requesting callback…")
        return sent
    }

    suspend fun setPark(deviceId: String, enabled: Boolean): Boolean {
        val device = findDevice(deviceId) ?: return false
        val action = if (enabled) "enable park" else "disable park"
        Log.d(TAG, "Action: $action (device='${device.name}')")
        val body = TataProtocol.encodeCommand(
            TataProtocol.setParkCommand(device.smsPassword, enabled),
        )
        val sent = smsSender.sendSms(device.pairPhoneNumber, body)
        if (sent) {
            preferences.setPendingMessage(
                device.id,
                if (enabled) "Enabling park zone…" else "Clearing park zone…",
            )
        }
        return sent
    }

    suspend fun setService(deviceId: String, enabled: Boolean): Boolean {
        val device = findDevice(deviceId) ?: return false
        val action = if (enabled) "enable service" else "disable service"
        Log.d(TAG, "Action: $action (device='${device.name}')")
        val body = TataProtocol.encodeCommand(
            TataProtocol.setServiceCommand(device.smsPassword, enabled),
        )
        val sent = smsSender.sendSms(device.pairPhoneNumber, body)
        if (sent) {
            preferences.setPendingMessage(
                device.id,
                if (enabled) "Enabling service…" else "Disabling service…",
            )
        }
        return sent
    }

    suspend fun requestConfig(deviceId: String): Boolean {
        val device = findDevice(deviceId) ?: return false
        Log.d(TAG, "Action: get config (device='${device.name}')")
        val body = TataProtocol.encodeCommand(TataProtocol.getConfigCommand(device.smsPassword))
        val sent = smsSender.sendSms(device.pairPhoneNumber, body)
        if (sent) preferences.beginConfigRequest(device.id)
        return sent
    }

    suspend fun sendConfigUpdate(
        deviceId: String,
        update: ConfigUpdate,
        pendingChange: PendingConfigChange,
    ): Boolean {
        val device = findDevice(deviceId) ?: return false
        Log.d(TAG, "Action: set config (device='${device.name}')")
        val body = TataProtocol.encodeCommand(
            TataProtocol.setConfigCommand(device.smsPassword, update),
        )
        val sent = smsSender.sendSms(device.pairPhoneNumber, body)
        if (sent) preferences.beginConfigRequest(device.id, pendingChange)
        return sent
    }

    private suspend fun findDevice(deviceId: String): DeviceState? =
        preferences.current().devices.firstOrNull { it.id == deviceId }

    private companion object {
        const val TAG = "TataCommandDispatcher"
    }
}

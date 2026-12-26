package com.tomicooler.tata.app.data

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.telephony.SubscriptionManager
import android.telephony.TelephonyManager
import androidx.core.content.ContextCompat
import com.tomicooler.tata.app.ui.sanitizePhoneNumber

object OwnPhoneNumberProvider {

    fun hasReadPhoneNumbersPermission(context: Context): Boolean =
        ContextCompat.checkSelfPermission(
            context,
            Manifest.permission.READ_PHONE_NUMBERS,
        ) == PackageManager.PERMISSION_GRANTED

    @SuppressLint("MissingPermission")
    fun getMainPhoneNumber(context: Context): String? {
        if (!hasReadPhoneNumbersPermission(context)) return null

        val subManager = context.getSystemService(SubscriptionManager::class.java)
        if (subManager != null) {
            val fromSub = getFromSubscriptionManager(subManager)
            if (fromSub != null) return fromSub
        }

        val telephony = context.getSystemService(TelephonyManager::class.java)
        if (telephony != null) {
            try {
                @Suppress("DEPRECATION")
                val raw = telephony.line1Number.orEmpty()
                val sanitized = sanitizePhoneNumber(raw)
                if (sanitized.isNotEmpty()) return sanitized
            } catch (_: SecurityException) {
            }
        }

        return null
    }

    @SuppressLint("MissingPermission")
    private fun getFromSubscriptionManager(subManager: SubscriptionManager): String? {
        val preferredSubIds = buildList {
            val voiceId = SubscriptionManager.getDefaultVoiceSubscriptionId()
            if (voiceId != SubscriptionManager.INVALID_SUBSCRIPTION_ID) add(voiceId)
            val smsId = SubscriptionManager.getDefaultSmsSubscriptionId()
            if (smsId != SubscriptionManager.INVALID_SUBSCRIPTION_ID && smsId !in this) add(smsId)
            if (SubscriptionManager.DEFAULT_SUBSCRIPTION_ID !in this) {
                add(SubscriptionManager.DEFAULT_SUBSCRIPTION_ID)
            }
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            for (subId in preferredSubIds) {
                try {
                    val sanitized = sanitizePhoneNumber(subManager.getPhoneNumber(subId))
                    if (sanitized.isNotEmpty()) return sanitized
                } catch (_: Exception) {
                }
            }
            val activeSubs = try {
                subManager.activeSubscriptionInfoList.orEmpty()
            } catch (_: SecurityException) {
                emptyList()
            }
            for (info in activeSubs) {
                try {
                    val sanitized = sanitizePhoneNumber(subManager.getPhoneNumber(info.subscriptionId))
                    if (sanitized.isNotEmpty()) return sanitized
                } catch (_: Exception) {
                }
            }
        } else {
            val activeSubs = try {
                subManager.activeSubscriptionInfoList.orEmpty()
            } catch (_: SecurityException) {
                emptyList()
            }
            val ordered = activeSubs.sortedBy { info ->
                val idx = preferredSubIds.indexOf(info.subscriptionId)
                if (idx >= 0) idx else Int.MAX_VALUE
            }
            for (info in ordered) {
                try {
                    @Suppress("DEPRECATION")
                    val sanitized = sanitizePhoneNumber(info.number.orEmpty())
                    if (sanitized.isNotEmpty()) return sanitized
                } catch (_: SecurityException) {
                }
            }
        }

        return null
    }
}

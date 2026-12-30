package com.tomicooler.tata.app.sms

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.telephony.SmsManager
import android.util.Log
import androidx.core.content.ContextCompat

class SmsSender(private val context: Context) {
    fun hasSendPermission(): Boolean =
        ContextCompat.checkSelfPermission(context, Manifest.permission.SEND_SMS) ==
            PackageManager.PERMISSION_GRANTED

    fun sendSms(phoneNumber: String, message: String): Boolean {
        if (!hasSendPermission() || phoneNumber.isBlank()) {
            return false
        }
        val manager = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            context.getSystemService(SmsManager::class.java)
        } else {
            @Suppress("DEPRECATION")
            SmsManager.getDefault()
        } ?: return false

        Log.d(TAG, "Sending SMS (${message.length} chars): $message")

        return try {
            val parts = manager.divideMessage(message)
            if (parts.size <= 1) {
                manager.sendTextMessage(phoneNumber, null, message, null, null)
            } else {
                manager.sendMultipartTextMessage(phoneNumber, null, parts, null, null)
            }
            true
        } catch (e: Exception) {
            Log.w(TAG, "Failed to send SMS", e)
            false
        }
    }

    private companion object {
        const val TAG = "TataSmsSender"
    }
}

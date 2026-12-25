package com.tomicooler.tata.app.data

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import com.tomicooler.tata.app.MainActivity
import com.tomicooler.tata.app.R
import com.tomicooler.tata.proto.EventType

object NotificationHelper {
    private const val CHANNEL_ID = "tata_alerts"
    const val EXTRA_DEVICE_ID = "com.tomicooler.tata.app.EXTRA_DEVICE_ID"

    fun ensureChannel(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java)
        val channel = NotificationChannel(
            CHANNEL_ID,
            context.getString(R.string.notification_channel_name),
            NotificationManager.IMPORTANCE_HIGH,
        )
        manager.createNotificationChannel(channel)
    }

    fun showStatusNotification(
        context: Context,
        deviceId: String,
        deviceName: String,
        eventType: EventType,
    ) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS)
            != PackageManager.PERMISSION_GRANTED
        ) {
            return
        }

        ensureChannel(context)

        val messageRes = when (eventType) {
            EventType.EVENT_TYPE_PARKING_DETECTED -> R.string.status_park_detected
            EventType.EVENT_TYPE_PARKING_UPDATED -> R.string.status_park_location_updated
            EventType.EVENT_TYPE_CAR_THEFT_DETECTED -> R.string.status_car_theft
            EventType.EVENT_TYPE_LOW_BATTERY -> R.string.status_low_battery
            else -> R.string.notification_text
        }
        val text = context.getString(messageRes)
        val appName = context.getString(R.string.app_name)
        val title = if (deviceName.isNotBlank()) "$appName · $deviceName" else appName
        val notificationId = (deviceId.hashCode() and 0x7fffffff).coerceAtLeast(1)

        val intent = Intent(context, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            putExtra(EXTRA_DEVICE_ID, deviceId)
        }
        val pendingIntent = PendingIntent.getActivity(
            context,
            notificationId,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        val notification = NotificationCompat.Builder(context, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(text))
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setAutoCancel(true)
            .setContentIntent(pendingIntent)
            .build()

        NotificationManagerCompat.from(context).notify(notificationId, notification)
    }

    fun cancel(context: Context) {
        NotificationManagerCompat.from(context).cancelAll()
    }
}

package com.tomicooler.tata.app.data

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.Build
import android.os.CancellationSignal
import android.os.Looper
import androidx.core.content.ContextCompat
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.coroutines.resume
import kotlin.math.cos

const val INITIAL_PHONE_RADIUS_METERS = 5_000.0

data class PhoneCoordinates(
    val latitude: Double,
    val longitude: Double,
)

data class BoundingBox(
    val north: Double,
    val south: Double,
    val east: Double,
    val west: Double,
)

object PhoneLocationProvider {

    fun hasLocationPermission(context: Context): Boolean {
        val fine = ContextCompat.checkSelfPermission(
            context,
            Manifest.permission.ACCESS_FINE_LOCATION,
        ) == PackageManager.PERMISSION_GRANTED
        val coarse = ContextCompat.checkSelfPermission(
            context,
            Manifest.permission.ACCESS_COARSE_LOCATION,
        ) == PackageManager.PERMISSION_GRANTED
        return fine || coarse
    }

    @SuppressLint("MissingPermission")
    fun getLastKnownLocation(context: Context): PhoneCoordinates? {
        if (!hasLocationPermission(context)) return null
        val manager = context.getSystemService(LocationManager::class.java) ?: return null
        val providers = buildList {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                add(LocationManager.FUSED_PROVIDER)
            }
            add(LocationManager.GPS_PROVIDER)
            add(LocationManager.NETWORK_PROVIDER)
            add(LocationManager.PASSIVE_PROVIDER)
        }
        val best = providers.mapNotNull { provider ->
            try {
                manager.getLastKnownLocation(provider)
            } catch (_: Exception) {
                null
            }
        }.maxByOrNull { it.time }

        return best?.let { PhoneCoordinates(it.latitude, it.longitude) }
    }

    @SuppressLint("MissingPermission")
    fun locationUpdates(
        context: Context,
        minTimeMs: Long = 5_000L,
        minDistanceMeters: Float = 5f,
    ): Flow<PhoneCoordinates> = callbackFlow {
        if (!hasLocationPermission(context)) {
            close()
            return@callbackFlow
        }
        val manager = context.getSystemService(LocationManager::class.java)
        if (manager == null) {
            close()
            return@callbackFlow
        }

        getLastKnownLocation(context)?.let { trySend(it) }

        val listener = object : LocationListener {
            override fun onLocationChanged(location: Location) {
                trySend(PhoneCoordinates(location.latitude, location.longitude))
            }
        }

        val providers = buildList {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
                isEnabledSafe(manager, LocationManager.FUSED_PROVIDER)
            ) {
                add(LocationManager.FUSED_PROVIDER)
            } else {
                if (isEnabledSafe(manager, LocationManager.GPS_PROVIDER)) {
                    add(LocationManager.GPS_PROVIDER)
                }
                if (isEnabledSafe(manager, LocationManager.NETWORK_PROVIDER)) {
                    add(LocationManager.NETWORK_PROVIDER)
                }
            }
        }

        for (provider in providers) {
            try {
                manager.requestLocationUpdates(
                    provider,
                    minTimeMs,
                    minDistanceMeters,
                    listener,
                    Looper.getMainLooper(),
                )
            } catch (_: Exception) {
            }
        }

        awaitClose {
            try {
                manager.removeUpdates(listener)
            } catch (_: Exception) {
            }
        }
    }

    @SuppressLint("MissingPermission")
    suspend fun getCurrentLocation(
        context: Context,
        timeoutMs: Long = 10_000L,
    ): PhoneCoordinates? {
        if (!hasLocationPermission(context)) return null
        val manager = context.getSystemService(LocationManager::class.java) ?: return null

        val candidateProviders = buildList {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                add(LocationManager.FUSED_PROVIDER)
            }
            add(LocationManager.NETWORK_PROVIDER)
            add(LocationManager.GPS_PROVIDER)
        }
        val provider = candidateProviders.firstOrNull { isEnabledSafe(manager, it) }
            ?: return getLastKnownLocation(context)

        return withTimeoutOrNull(timeoutMs) {
            suspendCancellableCoroutine { cont ->
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    val signal = CancellationSignal()
                    cont.invokeOnCancellation { signal.cancel() }
                    try {
                        manager.getCurrentLocation(provider, signal, context.mainExecutor) { loc ->
                            if (cont.isActive) {
                                cont.resume(loc?.let { PhoneCoordinates(it.latitude, it.longitude) })
                            }
                        }
                    } catch (_: Exception) {
                        if (cont.isActive) cont.resume(null)
                    }
                } else {
                    val listener = object : LocationListener {
                        override fun onLocationChanged(location: Location) {
                            if (cont.isActive) {
                                cont.resume(PhoneCoordinates(location.latitude, location.longitude))
                            }
                        }
                    }
                    cont.invokeOnCancellation {
                        try {
                            manager.removeUpdates(listener)
                        } catch (_: Exception) {
                        }
                    }
                    try {
                        @Suppress("DEPRECATION")
                        manager.requestSingleUpdate(provider, listener, Looper.getMainLooper())
                    } catch (_: Exception) {
                        if (cont.isActive) cont.resume(null)
                    }
                }
            }
        } ?: getLastKnownLocation(context)
    }

    fun boundingBoxForRadius(
        latitude: Double,
        longitude: Double,
        radiusMeters: Double = INITIAL_PHONE_RADIUS_METERS,
    ): BoundingBox {
        val metersPerDegLat = 111_320.0
        val deltaLat = radiusMeters / metersPerDegLat
        val cosLat = cos(Math.toRadians(latitude)).coerceAtLeast(0.01)
        val deltaLon = radiusMeters / (metersPerDegLat * cosLat)
        return BoundingBox(
            north = (latitude + deltaLat).coerceIn(-85.0, 85.0),
            south = (latitude - deltaLat).coerceIn(-85.0, 85.0),
            east = (longitude + deltaLon).coerceIn(-180.0, 180.0),
            west = (longitude - deltaLon).coerceIn(-180.0, 180.0),
        )
    }

    private fun isEnabledSafe(manager: LocationManager, provider: String): Boolean =
        try {
            manager.isProviderEnabled(provider)
        } catch (_: Exception) {
            false
        }
}

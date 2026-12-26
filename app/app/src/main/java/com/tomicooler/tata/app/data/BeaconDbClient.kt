package com.tomicooler.tata.app.data

import com.tomicooler.tata.proto.CellTower
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.BufferedReader
import java.io.InputStreamReader
import java.io.OutputStreamWriter
import java.net.HttpURLConnection
import java.net.URL

data class CellLocationResult(
    val latitude: Double,
    val longitude: Double,
    val accuracyMeters: Float,
)

/**
 * Resolves GSM cell tower observations (`AT+CENG`) into approximate coordinates using the
 * public, zero-API-key beaconDB geolocation API (MLS/Ichnaea-compatible).
 */
object BeaconDbClient {
    const val ENDPOINT = "https://api.beacondb.net/v1/geolocate"
    private const val USER_AGENT = "tATA-Android/2.0 (https://github.com/tomicooler/tATA)"
    private const val CONNECT_TIMEOUT_MS = 3_500
    private const val READ_TIMEOUT_MS = 4_000

    private val LAT_REGEX = Regex(""""lat"\s*:\s*(-?\d+(?:\.\d+)?)""")
    private val LNG_REGEX = Regex(""""lng"\s*:\s*(-?\d+(?:\.\d+)?)""")
    private val ACC_REGEX = Regex(""""accuracy"\s*:\s*(\d+(?:\.\d+)?)""")

    internal fun buildRequestJson(towers: List<CellTower>): String {
        val sb = StringBuilder()
        sb.append("""{"cellTowers":[""")
        towers.forEachIndexed { index, tower ->
            if (index > 0) sb.append(',')
            sb.append("""{"radioType":"gsm",""")
            sb.append(""""mobileCountryCode":${tower.mcc},""")
            sb.append(""""mobileNetworkCode":${tower.mnc},""")
            sb.append(""""locationAreaCode":${tower.lac},""")
            sb.append(""""cellId":${tower.cellId},""")
            sb.append(""""signalStrength":${tower.signalDbm}}""")
        }
        sb.append("]}")
        return sb.toString()
    }

    internal fun parseResponseJson(body: String): CellLocationResult? {
        val lat = LAT_REGEX.find(body)?.groupValues?.getOrNull(1)?.toDoubleOrNull() ?: return null
        val lng = LNG_REGEX.find(body)?.groupValues?.getOrNull(1)?.toDoubleOrNull() ?: return null
        val acc = ACC_REGEX.find(body)?.groupValues?.getOrNull(1)?.toFloatOrNull() ?: 1000f
        if (lat !in -90.0..90.0 || lng !in -180.0..180.0) return null
        return CellLocationResult(
            latitude = lat,
            longitude = lng,
            accuracyMeters = acc.coerceAtLeast(1f),
        )
    }

    fun formatCellSummary(towers: List<CellTower>): String =
        towers.take(3).joinToString(",") { t ->
            "${t.mcc}-${t.mnc}-${t.lac}-${t.cellId}@${t.signalDbm}"
        }

    suspend fun geolocate(towers: List<CellTower>): CellLocationResult? =
        withContext(Dispatchers.IO) {
            if (towers.isEmpty()) return@withContext null
            var connection: HttpURLConnection? = null
            try {
                connection = (URL(ENDPOINT).openConnection() as HttpURLConnection).apply {
                    requestMethod = "POST"
                    connectTimeout = CONNECT_TIMEOUT_MS
                    readTimeout = READ_TIMEOUT_MS
                    doOutput = true
                    setRequestProperty("Content-Type", "application/json")
                    setRequestProperty("User-Agent", USER_AGENT)
                }
                OutputStreamWriter(connection.outputStream, Charsets.UTF_8).use { writer ->
                    writer.write(buildRequestJson(towers))
                }
                if (connection.responseCode !in 200..299) {
                    return@withContext null
                }
                val body = BufferedReader(
                    InputStreamReader(connection.inputStream, Charsets.UTF_8),
                ).use { it.readText() }
                parseResponseJson(body)
            } catch (_: Exception) {
                null
            } finally {
                connection?.disconnect()
            }
        }
}

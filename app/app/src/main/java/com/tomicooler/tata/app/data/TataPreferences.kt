package com.tomicooler.tata.app.data

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.doublePreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.floatPreferencesKey
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import com.tomicooler.tata.proto.DeviceConfig
import com.tomicooler.tata.proto.EventType
import com.tomicooler.tata.proto.StatusUpdate
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import java.util.UUID

private val Context.tataDataStore by preferencesDataStore(name = "tata")

const val MAX_DEVICES = 5
const val DEFAULT_SMS_PASSWORD = "12345"

data class CarState(
    val latitude: Double,
    val longitude: Double,
    val accuracyMeters: Float,
    val battery: Float,
    val timestampMs: Long,
    val isCellEstimate: Boolean = false,
)

data class ParkState(
    val latitude: Double,
    val longitude: Double,
    val accuracyMeters: Float,
)

data class DeviceConfigState(
    val phoneNumber: String = "",
    val serviceEnabled: Boolean = true,
    val locatorPollCount: Int = 60,
    val checkPeriodSeconds: Int = 900,
    val callAfterBoot: Boolean = true,
    val debugAlerts: Boolean = true,
    val batteryAlerts: Boolean = true,
    val detectParking: Boolean = true,
    val keepNSms: Int = 20,
)

data class PendingConfigChange(
    val newPassword: String? = null,
    val newPhoneNumber: String? = null,
)

data class DeviceState(
    val id: String,
    val name: String,
    val pairPhoneNumber: String,
    val smsPassword: String = DEFAULT_SMS_PASSWORD,
    val carLocation: CarState? = null,
    val parkLocation: ParkState? = null,
    val serviceEnabled: Boolean = true,
    val lastUpdateMs: Long = 0L,
    val lastEventType: EventType = EventType.EVENT_TYPE_UNSPECIFIED,
    val deviceConfig: DeviceConfigState? = null,
    val lastConfigError: String? = null,
    val pendingStatusMessage: String? = null,
    val isConfigLoading: Boolean = false,
)

data class TataUiState(
    val devices: List<DeviceState> = emptyList(),
    val selectedDeviceId: String? = null,
    val mapDarkTheme: Boolean? = null,
    val isLoaded: Boolean = false,
) {
    val selectedDevice: DeviceState?
        get() = devices.firstOrNull { it.id == selectedDeviceId } ?: devices.firstOrNull()

    val canAddDevice: Boolean
        get() = devices.size < MAX_DEVICES
}

sealed interface DeviceSaveResult {
    data class Success(val deviceId: String) : DeviceSaveResult
    data object EmptyName : DeviceSaveResult
    data object DuplicateName : DeviceSaveResult
    data object EmptyPhone : DeviceSaveResult
    data object InvalidPhone : DeviceSaveResult
    data object DuplicatePhone : DeviceSaveResult
    data object LimitReached : DeviceSaveResult
    data object NotFound : DeviceSaveResult
}

class TataPreferences internal constructor(
    private val dataStore: DataStore<Preferences>,
) {
    constructor(context: Context) : this(context.tataDataStore)

    private object MetaKeys {
        val DEVICE_IDS = stringPreferencesKey("device_ids")
        val SELECTED_DEVICE_ID = stringPreferencesKey("selected_device_id")
        val MAP_DARK_THEME = booleanPreferencesKey("map_dark_theme")
    }

    private class DeviceKeys(id: String) {
        private val p = "dev_${id}_"

        val name = stringPreferencesKey("${p}name")
        val pairPhone = stringPreferencesKey("${p}pair_phone")
        val smsPassword = stringPreferencesKey("${p}sms_password")

        val hasCar = booleanPreferencesKey("${p}has_car")
        val carLat = doublePreferencesKey("${p}car_lat")
        val carLon = doublePreferencesKey("${p}car_lon")
        val carAcc = floatPreferencesKey("${p}car_acc")
        val carBat = floatPreferencesKey("${p}car_bat")
        val carTs = longPreferencesKey("${p}car_ts")
        val carIsCell = booleanPreferencesKey("${p}car_is_cell")

        val hasPark = booleanPreferencesKey("${p}has_park")
        val parkLat = doublePreferencesKey("${p}park_lat")
        val parkLon = doublePreferencesKey("${p}park_lon")
        val parkAcc = floatPreferencesKey("${p}park_acc")

        val serviceEnabled = booleanPreferencesKey("${p}service_enabled")
        val lastUpdateMs = longPreferencesKey("${p}last_update_ms")
        val lastEventType = intPreferencesKey("${p}last_event_type")

        val hasCfg = booleanPreferencesKey("${p}has_cfg")
        val cfgPhone = stringPreferencesKey("${p}cfg_phone")
        val cfgService = booleanPreferencesKey("${p}cfg_service")
        val cfgPolls = intPreferencesKey("${p}cfg_polls")
        val cfgCheckSecs = intPreferencesKey("${p}cfg_check_secs")
        val cfgBootCall = booleanPreferencesKey("${p}cfg_boot_call")
        val cfgDebugAlerts = booleanPreferencesKey("${p}cfg_debug_alerts")
        val cfgBatAlerts = booleanPreferencesKey("${p}cfg_bat_alerts")
        val cfgDetectParking = booleanPreferencesKey("${p}cfg_detect_parking")
        val cfgKeepNSms = intPreferencesKey("${p}cfg_keep_n_sms")

        val lastCfgError = stringPreferencesKey("${p}last_cfg_error")
        val pendingMessage = stringPreferencesKey("${p}pending_message")
        val configLoading = booleanPreferencesKey("${p}config_loading")
        val pendingNewPassword = stringPreferencesKey("${p}pending_new_password")
        val pendingNewPhone = stringPreferencesKey("${p}pending_new_phone")

        fun allKeys(): List<Preferences.Key<*>> = listOf(
            name,
            pairPhone,
            smsPassword,
            hasCar,
            carLat,
            carLon,
            carAcc,
            carBat,
            carTs,
            carIsCell,
            hasPark,
            parkLat,
            parkLon,
            parkAcc,
            serviceEnabled,
            lastUpdateMs,
            lastEventType,
            hasCfg,
            cfgPhone,
            cfgService,
            cfgPolls,
            cfgCheckSecs,
            cfgBootCall,
            cfgDebugAlerts,
            cfgBatAlerts,
            cfgDetectParking,
            cfgKeepNSms,
            lastCfgError,
            pendingMessage,
            configLoading,
            pendingNewPassword,
            pendingNewPhone,
        )
    }

    val state: Flow<TataUiState> = dataStore.data.map { prefs ->
        val ids = parseDeviceIds(prefs[MetaKeys.DEVICE_IDS].orEmpty())
        val devices = ids.map { id -> readDevice(prefs, id) }
        val storedSelected = prefs[MetaKeys.SELECTED_DEVICE_ID]
        val selectedId = if (storedSelected != null && ids.contains(storedSelected)) {
            storedSelected
        } else {
            ids.firstOrNull()
        }
        TataUiState(
            devices = devices,
            selectedDeviceId = selectedId,
            mapDarkTheme = prefs[MetaKeys.MAP_DARK_THEME],
            isLoaded = true,
        )
    }

    suspend fun current(): TataUiState = state.first()

    suspend fun setMapDarkTheme(dark: Boolean) {
        dataStore.edit { prefs ->
            prefs[MetaKeys.MAP_DARK_THEME] = dark
        }
    }

    suspend fun selectDevice(deviceId: String) {
        dataStore.edit { prefs ->
            val ids = parseDeviceIds(prefs[MetaKeys.DEVICE_IDS].orEmpty())
            if (ids.contains(deviceId)) {
                prefs[MetaKeys.SELECTED_DEVICE_ID] = deviceId
            }
        }
    }

    suspend fun addDevice(
        name: String,
        phoneNumber: String,
        password: String,
    ): DeviceSaveResult {
        var result: DeviceSaveResult = DeviceSaveResult.LimitReached
        dataStore.edit { prefs ->
            val ids = parseDeviceIds(prefs[MetaKeys.DEVICE_IDS].orEmpty())
            if (ids.size >= MAX_DEVICES) {
                result = DeviceSaveResult.LimitReached
                return@edit
            }

            val validationError = validateDeviceFields(
                prefs = prefs,
                existingIds = ids,
                editingDeviceId = null,
                name = name,
                phoneNumber = phoneNumber,
            )
            if (validationError != null) {
                result = validationError
                return@edit
            }

            val newId = UUID.randomUUID().toString()
            val keys = DeviceKeys(newId)
            prefs[keys.name] = name.trim()
            prefs[keys.pairPhone] = phoneNumber.trim()
            prefs[keys.smsPassword] = password.ifEmpty { DEFAULT_SMS_PASSWORD }
            prefs[keys.serviceEnabled] = true

            val updatedIds = ids + newId
            prefs[MetaKeys.DEVICE_IDS] = serializeDeviceIds(updatedIds)
            prefs[MetaKeys.SELECTED_DEVICE_ID] = newId
            result = DeviceSaveResult.Success(newId)
        }
        return result
    }

    suspend fun updateDevice(
        deviceId: String,
        name: String,
        phoneNumber: String,
        password: String,
    ): DeviceSaveResult {
        var result: DeviceSaveResult = DeviceSaveResult.NotFound
        dataStore.edit { prefs ->
            val ids = parseDeviceIds(prefs[MetaKeys.DEVICE_IDS].orEmpty())
            if (!ids.contains(deviceId)) {
                result = DeviceSaveResult.NotFound
                return@edit
            }

            val validationError = validateDeviceFields(
                prefs = prefs,
                existingIds = ids,
                editingDeviceId = deviceId,
                name = name,
                phoneNumber = phoneNumber,
            )
            if (validationError != null) {
                result = validationError
                return@edit
            }

            val keys = DeviceKeys(deviceId)
            prefs[keys.name] = name.trim()
            prefs[keys.pairPhone] = phoneNumber.trim()
            prefs[keys.smsPassword] = password
            result = DeviceSaveResult.Success(deviceId)
        }
        return result
    }

    suspend fun deleteDevice(deviceId: String): Boolean {
        var deleted = false
        dataStore.edit { prefs ->
            val ids = parseDeviceIds(prefs[MetaKeys.DEVICE_IDS].orEmpty())
            if (!ids.contains(deviceId)) {
                return@edit
            }

            val keys = DeviceKeys(deviceId)
            for (key in keys.allKeys()) {
                prefs.remove(key)
            }

            val remaining = ids.filterNot { it == deviceId }
            prefs[MetaKeys.DEVICE_IDS] = serializeDeviceIds(remaining)
            val currentSelected = prefs[MetaKeys.SELECTED_DEVICE_ID]
            if (currentSelected == deviceId || currentSelected !in remaining) {
                val next = remaining.firstOrNull()
                if (next != null) {
                    prefs[MetaKeys.SELECTED_DEVICE_ID] = next
                } else {
                    prefs.remove(MetaKeys.SELECTED_DEVICE_ID)
                }
            }
            deleted = true
        }
        return deleted
    }

    suspend fun setPendingMessage(deviceId: String, message: String?) {
        dataStore.edit { prefs ->
            val ids = parseDeviceIds(prefs[MetaKeys.DEVICE_IDS].orEmpty())
            if (!ids.contains(deviceId)) return@edit
            val keys = DeviceKeys(deviceId)
            if (message == null) {
                prefs.remove(keys.pendingMessage)
            } else {
                prefs[keys.pendingMessage] = message
            }
        }
    }

    suspend fun beginConfigRequest(deviceId: String, pendingChange: PendingConfigChange? = null) {
        dataStore.edit { prefs ->
            val ids = parseDeviceIds(prefs[MetaKeys.DEVICE_IDS].orEmpty())
            if (!ids.contains(deviceId)) return@edit
            val keys = DeviceKeys(deviceId)
            prefs[keys.configLoading] = true
            prefs.remove(keys.lastCfgError)
            prefs[keys.pendingMessage] = if (pendingChange == null) {
                "Waiting for device configuration…"
            } else {
                "Saving configuration to device…"
            }
            if (pendingChange?.newPassword != null) {
                prefs[keys.pendingNewPassword] = pendingChange.newPassword
            } else {
                prefs.remove(keys.pendingNewPassword)
            }
            if (pendingChange?.newPhoneNumber != null) {
                prefs[keys.pendingNewPhone] = pendingChange.newPhoneNumber
            } else {
                prefs.remove(keys.pendingNewPhone)
            }
        }
    }

    suspend fun applyStatusUpdate(deviceId: String, update: StatusUpdate) {
        dataStore.edit { prefs ->
            val ids = parseDeviceIds(prefs[MetaKeys.DEVICE_IDS].orEmpty())
            if (!ids.contains(deviceId)) return@edit
            val keys = DeviceKeys(deviceId)

            prefs[keys.lastUpdateMs] = System.currentTimeMillis()
            prefs[keys.lastEventType] = update.eventTypeValue
            if (update.cellTowersList.isNotEmpty()) {
                prefs[keys.pendingMessage] = "Resolving cell tower location…"
            } else {
                prefs.remove(keys.pendingMessage)
            }

            if (update.hasCarLocation() && update.carLocation.hasPosition()) {
                val car = update.carLocation
                prefs[keys.hasCar] = true
                prefs[keys.carLat] = car.position.latitude
                prefs[keys.carLon] = car.position.longitude
                prefs[keys.carAcc] = car.accuracy
                prefs[keys.carBat] = car.battery
                prefs[keys.carTs] = car.timestampMs
                prefs[keys.carIsCell] = false
            }

            if (update.hasParkLocation() && update.parkLocation.hasPosition()) {
                val park = update.parkLocation
                prefs[keys.hasPark] = true
                prefs[keys.parkLat] = park.position.latitude
                prefs[keys.parkLon] = park.position.longitude
                prefs[keys.parkAcc] = park.accuracy
            } else {
                prefs[keys.hasPark] = false
            }

            if (update.hasServiceEnabled()) {
                prefs[keys.serviceEnabled] = update.serviceEnabled
            }
        }
    }

    suspend fun applyCellLocation(
        deviceId: String,
        location: CellLocationResult,
        battery: Float?,
        timestampMs: Long = System.currentTimeMillis(),
    ) {
        dataStore.edit { prefs ->
            val ids = parseDeviceIds(prefs[MetaKeys.DEVICE_IDS].orEmpty())
            if (!ids.contains(deviceId)) return@edit
            val keys = DeviceKeys(deviceId)

            prefs[keys.hasCar] = true
            prefs[keys.carLat] = location.latitude
            prefs[keys.carLon] = location.longitude
            prefs[keys.carAcc] = location.accuracyMeters
            prefs[keys.carBat] = battery ?: (prefs[keys.carBat] ?: 1f)
            prefs[keys.carTs] = timestampMs
            prefs[keys.carIsCell] = true
            prefs[keys.lastUpdateMs] = timestampMs
            prefs.remove(keys.pendingMessage)
        }
    }

    suspend fun applyDeviceConfig(deviceId: String, config: DeviceConfig) {
        dataStore.edit { prefs ->
            val ids = parseDeviceIds(prefs[MetaKeys.DEVICE_IDS].orEmpty())
            if (!ids.contains(deviceId)) return@edit
            val keys = DeviceKeys(deviceId)

            prefs[keys.hasCfg] = true
            prefs[keys.cfgPhone] = config.phoneNumber
            prefs[keys.cfgService] = config.serviceEnabled
            prefs[keys.cfgPolls] = config.locatorPollCount
            prefs[keys.cfgCheckSecs] = config.checkPeriodSeconds
            prefs[keys.cfgBootCall] = config.callAfterBoot
            prefs[keys.cfgDebugAlerts] = config.debugAlerts
            prefs[keys.cfgBatAlerts] = config.batteryAlerts
            prefs[keys.cfgDetectParking] = config.detectParking
            prefs[keys.cfgKeepNSms] = config.keepNSms
            prefs[keys.serviceEnabled] = config.serviceEnabled
            prefs[keys.lastUpdateMs] = System.currentTimeMillis()
            prefs[keys.configLoading] = false
            prefs.remove(keys.lastCfgError)
            prefs.remove(keys.pendingMessage)

            // Keep local SMS password in sync after a confirmed password change so we don't lock ourselves out.
            val pendingPassword = prefs[keys.pendingNewPassword]
            if (!pendingPassword.isNullOrEmpty()) {
                prefs[keys.smsPassword] = pendingPassword
            }
            prefs.remove(keys.pendingNewPassword)
            prefs.remove(keys.pendingNewPhone)
        }
    }

    suspend fun applyConfigError(deviceId: String, error: String) {
        dataStore.edit { prefs ->
            val ids = parseDeviceIds(prefs[MetaKeys.DEVICE_IDS].orEmpty())
            if (!ids.contains(deviceId)) return@edit
            val keys = DeviceKeys(deviceId)

            prefs[keys.lastCfgError] = error
            prefs[keys.configLoading] = false
            prefs.remove(keys.pendingMessage)
            prefs.remove(keys.pendingNewPassword)
            prefs.remove(keys.pendingNewPhone)
        }
    }

    suspend fun clearConfigError(deviceId: String) {
        dataStore.edit { prefs ->
            val ids = parseDeviceIds(prefs[MetaKeys.DEVICE_IDS].orEmpty())
            if (!ids.contains(deviceId)) return@edit
            prefs.remove(DeviceKeys(deviceId).lastCfgError)
        }
    }

    private fun validateDeviceFields(
        prefs: Preferences,
        existingIds: List<String>,
        editingDeviceId: String?,
        name: String,
        phoneNumber: String,
    ): DeviceSaveResult? {
        val trimmedName = name.trim()
        if (trimmedName.isEmpty()) return DeviceSaveResult.EmptyName

        val trimmedPhone = phoneNumber.trim()
        if (trimmedPhone.isEmpty()) return DeviceSaveResult.EmptyPhone

        val normalizedPhone = normalizePhone(trimmedPhone)
        val digitsOnly = normalizedPhone.removePrefix("+")
        if (digitsOnly.isEmpty() || !digitsOnly.all { it.isDigit() }) {
            return DeviceSaveResult.InvalidPhone
        }

        for (id in existingIds) {
            if (id == editingDeviceId) continue
            val keys = DeviceKeys(id)
            val existingName = prefs[keys.name].orEmpty().trim()
            if (existingName.equals(trimmedName, ignoreCase = true)) {
                return DeviceSaveResult.DuplicateName
            }
            val existingPhone = normalizePhone(prefs[keys.pairPhone].orEmpty())
            if (existingPhone.isNotEmpty() && existingPhone == normalizedPhone) {
                return DeviceSaveResult.DuplicatePhone
            }
        }
        return null
    }

    private fun readDevice(prefs: Preferences, id: String): DeviceState {
        val keys = DeviceKeys(id)
        val car = if (prefs[keys.hasCar] == true) {
            CarState(
                latitude = prefs[keys.carLat] ?: 0.0,
                longitude = prefs[keys.carLon] ?: 0.0,
                accuracyMeters = prefs[keys.carAcc] ?: 0f,
                battery = prefs[keys.carBat] ?: 0f,
                timestampMs = prefs[keys.carTs] ?: 0L,
                isCellEstimate = prefs[keys.carIsCell] ?: false,
            )
        } else {
            null
        }

        val park = if (prefs[keys.hasPark] == true) {
            ParkState(
                latitude = prefs[keys.parkLat] ?: 0.0,
                longitude = prefs[keys.parkLon] ?: 0.0,
                accuracyMeters = prefs[keys.parkAcc] ?: 0f,
            )
        } else {
            null
        }

        val cfg = if (prefs[keys.hasCfg] == true) {
            DeviceConfigState(
                phoneNumber = prefs[keys.cfgPhone].orEmpty(),
                serviceEnabled = prefs[keys.cfgService] ?: true,
                locatorPollCount = prefs[keys.cfgPolls] ?: 60,
                checkPeriodSeconds = prefs[keys.cfgCheckSecs] ?: 900,
                callAfterBoot = prefs[keys.cfgBootCall] ?: true,
                debugAlerts = prefs[keys.cfgDebugAlerts] ?: true,
                batteryAlerts = prefs[keys.cfgBatAlerts] ?: true,
                detectParking = prefs[keys.cfgDetectParking] ?: true,
                keepNSms = prefs[keys.cfgKeepNSms] ?: 20,
            )
        } else {
            null
        }

        return DeviceState(
            id = id,
            name = prefs[keys.name].orEmpty(),
            pairPhoneNumber = prefs[keys.pairPhone].orEmpty(),
            smsPassword = prefs[keys.smsPassword] ?: DEFAULT_SMS_PASSWORD,
            carLocation = car,
            parkLocation = park,
            serviceEnabled = prefs[keys.serviceEnabled] ?: true,
            lastUpdateMs = prefs[keys.lastUpdateMs] ?: 0L,
            lastEventType = EventType.forNumber(prefs[keys.lastEventType] ?: 0)
                ?: EventType.EVENT_TYPE_UNSPECIFIED,
            deviceConfig = cfg,
            lastConfigError = prefs[keys.lastCfgError],
            pendingStatusMessage = prefs[keys.pendingMessage],
            isConfigLoading = prefs[keys.configLoading] ?: false,
        )
    }

    companion object {
        internal fun parseDeviceIds(raw: String): List<String> =
            raw.split(',').map { it.trim() }.filter { it.isNotEmpty() }

        internal fun serializeDeviceIds(ids: List<String>): String = ids.joinToString(",")

        internal fun normalizePhone(phone: String): String =
            phone.trim().filterNot { it == ' ' || it == '-' || it == '(' || it == ')' }
    }
}

package com.tomicooler.tata.app.ui

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import com.tomicooler.tata.app.data.DeviceSaveResult
import com.tomicooler.tata.app.data.DeviceState
import com.tomicooler.tata.app.data.PendingConfigChange
import com.tomicooler.tata.app.data.TataPreferences
import com.tomicooler.tata.app.data.TataUiState
import com.tomicooler.tata.app.sms.CommandDispatcher
import com.tomicooler.tata.proto.ConfigUpdate
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

class MainViewModel(
    private val preferences: TataPreferences,
    private val dispatcher: CommandDispatcher,
) : ViewModel() {

    val uiState: StateFlow<TataUiState> = preferences.state.stateIn(
        scope = viewModelScope,
        started = SharingStarted.WhileSubscribed(5_000),
        initialValue = TataUiState(),
    )

    private val _toast = MutableSharedFlow<String>()
    val toast: SharedFlow<String> = _toast.asSharedFlow()

    fun selectDevice(deviceId: String) {
        viewModelScope.launch {
            preferences.selectDevice(deviceId)
        }
    }

    fun setMapDarkTheme(dark: Boolean) {
        viewModelScope.launch {
            preferences.setMapDarkTheme(dark)
        }
    }

    fun addDevice(
        name: String,
        phoneNumber: String,
        password: String,
        onResult: (DeviceSaveResult) -> Unit = {},
    ) {
        viewModelScope.launch {
            val result = preferences.addDevice(name, phoneNumber, password)
            if (result is DeviceSaveResult.Success) {
                _toast.emit("Device added")
            }
            onResult(result)
        }
    }

    fun updateDevice(
        deviceId: String,
        name: String,
        phoneNumber: String,
        password: String,
        onResult: (DeviceSaveResult) -> Unit = {},
    ) {
        viewModelScope.launch {
            val result = preferences.updateDevice(deviceId, name, phoneNumber, password)
            if (result is DeviceSaveResult.Success) {
                _toast.emit("Device saved")
            }
            onResult(result)
        }
    }

    fun deleteDevice(deviceId: String) {
        viewModelScope.launch {
            if (preferences.deleteDevice(deviceId)) {
                _toast.emit("Device deleted")
            }
        }
    }

    fun refreshLocation() = dispatchForSelected { device ->
        dispatcher.requestRefresh(device.id)
    }

    fun requestCall() = dispatchForSelected { device ->
        dispatcher.requestCall(device.id)
    }

    fun togglePark() = dispatchForSelected { device ->
        val enabled = device.parkLocation == null
        dispatcher.setPark(device.id, enabled)
    }

    fun toggleService() = dispatchForSelected { device ->
        val enabled = !device.serviceEnabled
        dispatcher.setService(device.id, enabled)
    }

    fun fetchDeviceConfig(deviceId: String) = dispatchForDevice(deviceId) { device ->
        dispatcher.requestConfig(device.id)
    }

    fun clearConfigError(deviceId: String) {
        viewModelScope.launch { preferences.clearConfigError(deviceId) }
    }

    fun sendConfigUpdate(
        deviceId: String,
        update: ConfigUpdate,
        pendingChange: PendingConfigChange,
    ) = dispatchForDevice(deviceId) { device ->
        dispatcher.sendConfigUpdate(device.id, update, pendingChange)
    }

    private fun dispatchForSelected(action: suspend (DeviceState) -> Boolean) {
        viewModelScope.launch {
            val device = uiState.value.selectedDevice
            if (device == null || device.pairPhoneNumber.isBlank()) {
                _toast.emit("Add a device in Settings first")
                return@launch
            }
            val sent = action(device)
            if (!sent) {
                _toast.emit("SMS permission is required to send commands")
            }
        }
    }

    private fun dispatchForDevice(
        deviceId: String,
        action: suspend (DeviceState) -> Boolean,
    ) {
        viewModelScope.launch {
            val device = uiState.value.devices.firstOrNull { it.id == deviceId }
            if (device == null || device.pairPhoneNumber.isBlank()) {
                _toast.emit("Add a device in Settings first")
                return@launch
            }
            val sent = action(device)
            if (!sent) {
                _toast.emit("SMS permission is required to send commands")
            }
        }
    }

    class Factory(
        private val preferences: TataPreferences,
        private val dispatcher: CommandDispatcher,
    ) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            return MainViewModel(preferences, dispatcher) as T
        }
    }
}

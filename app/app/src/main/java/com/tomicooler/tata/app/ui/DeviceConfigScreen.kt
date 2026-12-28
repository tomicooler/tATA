package com.tomicooler.tata.app.ui

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.CloudDownload
import androidx.compose.material.icons.filled.Contacts
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.tomicooler.tata.app.R
import com.tomicooler.tata.app.data.DeviceConfigState
import com.tomicooler.tata.app.data.DeviceState
import com.tomicooler.tata.app.data.OwnPhoneNumberProvider
import com.tomicooler.tata.app.data.PendingConfigChange
import com.tomicooler.tata.proto.ConfigUpdate
import com.tomicooler.tata.proto.configUpdate

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DeviceConfigScreen(
    device: DeviceState?,
    onFetchConfig: (deviceId: String) -> Unit,
    onSaveConfig: (deviceId: String, ConfigUpdate, PendingConfigChange) -> Unit,
    onDismissError: (deviceId: String) -> Unit,
    onBack: () -> Unit,
) {
    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text(stringResource(R.string.device_config_title))
                        if (device != null) {
                            Text(
                                text = "${device.name} · ${device.pairPhoneNumber}",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(
                            imageVector = Icons.AutoMirrored.Filled.ArrowBack,
                            contentDescription = "Back",
                        )
                    }
                },
            )
        },
    ) { innerPadding ->
        if (device == null) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(innerPadding)
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(
                    text = "No device selected. Add a device in Settings first.",
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
            return@Scaffold
        }

        val context = LocalContext.current
        val deviceId = device.id
        val base = device.deviceConfig ?: DeviceConfigState()
        val savedPhone = device.deviceConfig?.phoneNumber.orEmpty()

        var phone by remember(deviceId, base.phoneNumber) { mutableStateOf(base.phoneNumber) }
        var autoFilledPhone by remember(deviceId, base.phoneNumber) { mutableStateOf<String?>(null) }
        var newPassword by remember(deviceId) { mutableStateOf("") }
        var polls by remember(deviceId, base.locatorPollCount) {
            mutableStateOf(base.locatorPollCount.toString())
        }
        var checkMinutes by remember(deviceId, base.checkPeriodSeconds) {
            mutableStateOf((base.checkPeriodSeconds / 60).coerceIn(1, 1440).toString())
        }
        var keepNSms by remember(deviceId, base.keepNSms) {
            mutableStateOf(base.keepNSms.toString())
        }
        var debugAlerts by remember(deviceId, base.debugAlerts) {
            mutableStateOf(base.debugAlerts)
        }
        var batteryAlerts by remember(deviceId, base.batteryAlerts) {
            mutableStateOf(base.batteryAlerts)
        }
        var callOnPower by remember(deviceId, base.callOnPower) {
            mutableStateOf(base.callOnPower)
        }
        var detectParking by remember(deviceId, base.detectParking) {
            mutableStateOf(base.detectParking)
        }
        var validationError by remember(deviceId) { mutableStateOf<String?>(null) }
        var confirmLoadConfig by remember(deviceId) { mutableStateOf(false) }
        var pendingSendConfig by remember(deviceId) {
            mutableStateOf<Pair<ConfigUpdate, PendingConfigChange>?>(null)
        }

        if (confirmLoadConfig) {
            AlertDialog(
                onDismissRequest = { confirmLoadConfig = false },
                title = { Text("Load config from device?") },
                text = {
                    Text(
                        "Send an SMS to \"${device.name}\" to request its current configuration? (1 SMS)",
                    )
                },
                confirmButton = {
                    TextButton(
                        onClick = {
                            confirmLoadConfig = false
                            onDismissError(deviceId)
                            onFetchConfig(deviceId)
                        },
                    ) {
                        Text(stringResource(R.string.confirm_send_sms))
                    }
                },
                dismissButton = {
                    TextButton(onClick = { confirmLoadConfig = false }) {
                        Text(stringResource(R.string.cancel))
                    }
                },
            )
        }

        pendingSendConfig?.let { (update, pendingChange) ->
            AlertDialog(
                onDismissRequest = { pendingSendConfig = null },
                title = { Text("Send config to device?") },
                text = {
                    Text(
                        "Send an SMS to \"${device.name}\" to update its configuration? (1 SMS)",
                    )
                },
                confirmButton = {
                    TextButton(
                        onClick = {
                            pendingSendConfig = null
                            onSaveConfig(deviceId, update, pendingChange)
                            newPassword = ""
                        },
                    ) {
                        Text(stringResource(R.string.confirm_send_sms))
                    }
                },
                dismissButton = {
                    TextButton(onClick = { pendingSendConfig = null }) {
                        Text(stringResource(R.string.cancel))
                    }
                },
            )
        }

        val phoneNumberPermissionLauncher = rememberLauncherForActivityResult(
            ActivityResultContracts.RequestPermission(),
        ) { granted ->
            if (granted && base.phoneNumber.isEmpty() && phone.isBlank()) {
                OwnPhoneNumberProvider.getMainPhoneNumber(context)?.let { ownNumber ->
                    phone = ownNumber
                    autoFilledPhone = ownNumber
                }
            }
        }

        LaunchedEffect(deviceId, base.phoneNumber) {
            if (base.phoneNumber.isEmpty() && phone.isBlank()) {
                if (OwnPhoneNumberProvider.hasReadPhoneNumbersPermission(context)) {
                    OwnPhoneNumberProvider.getMainPhoneNumber(context)?.let { ownNumber ->
                        phone = ownNumber
                        autoFilledPhone = ownNumber
                    }
                } else {
                    phoneNumberPermissionLauncher.launch(Manifest.permission.READ_PHONE_NUMBERS)
                }
            }
        }

        val pickContactPhone = rememberContactPhonePicker { picked ->
            phone = picked.phoneNumber
            validationError = null
        }

        val phoneSupportingText = when {
            savedPhone.isEmpty() && autoFilledPhone != null && phone.trim() == autoFilledPhone ->
                "Defaulted to this phone's number — not yet saved to the tracker device"
            savedPhone.isEmpty() && phone.trim().isNotEmpty() ->
                "Not yet saved to the tracker device"
            device.deviceConfig != null && savedPhone.isEmpty() && phone.isBlank() ->
                "No alert phone number configured on the tracker device"
            else -> null
        }

        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (device.isConfigLoading) {
                LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
            }

            OutlinedButton(
                onClick = { confirmLoadConfig = true },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Icon(imageVector = Icons.Default.CloudDownload, contentDescription = null)
                Text("  Load current config from device")
            }

            val errorText = validationError ?: device.lastConfigError
            if (errorText != null) {
                Card(
                    colors = CardDefaults.cardColors(
                        containerColor = MaterialTheme.colorScheme.errorContainer,
                    ),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = errorText,
                        color = MaterialTheme.colorScheme.onErrorContainer,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(12.dp),
                    )
                }
            }

            OutlinedTextField(
                value = phone,
                onValueChange = { phone = it },
                label = { Text("Alert Phone Number") },
                placeholder = { Text("+36301234567") },
                supportingText = phoneSupportingText?.let { msg -> { Text(msg) } },
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Phone),
                singleLine = true,
                trailingIcon = {
                    IconButton(onClick = pickContactPhone) {
                        Icon(
                            imageVector = Icons.Default.Contacts,
                            contentDescription = stringResource(R.string.pick_from_contacts),
                        )
                    }
                },
                modifier = Modifier.fillMaxWidth(),
            )

            OutlinedTextField(
                value = newPassword,
                onValueChange = { newPassword = it },
                label = { Text("New SMS password (leave blank to keep)") },
                visualTransformation = PasswordVisualTransformation(),
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                OutlinedTextField(
                    value = polls,
                    onValueChange = { polls = it },
                    label = { Text("Polls (1–300)") },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    singleLine = true,
                    modifier = Modifier.weight(1f),
                )
                OutlinedTextField(
                    value = checkMinutes,
                    onValueChange = { checkMinutes = it },
                    label = { Text("Interval min (1–1440)") },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    singleLine = true,
                    modifier = Modifier.weight(1f),
                )
            }

            OutlinedTextField(
                value = keepNSms,
                onValueChange = { keepNSms = it },
                label = { Text("Keep newest SMS (1–100)") },
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )

            ConfigToggleRow("Debug alerts (map updates)", debugAlerts) { debugAlerts = it }
            ConfigToggleRow("Low battery alerts (<25%)", batteryAlerts) { batteryAlerts = it }
            ConfigToggleRow(
                label = "Call on boot & charging",
                checked = callOnPower,
                subtitle = "Calls when the device powers on or starts charging (e.g. car ignition)",
            ) { callOnPower = it }
            ConfigToggleRow("Automatic parking detection", detectParking) { detectParking = it }

            Button(
                onClick = {
                    validationError = null
                    val pollsInt = polls.toIntOrNull()
                    val minutesInt = checkMinutes.toIntOrNull()
                    val keepInt = keepNSms.toIntOrNull()
                    val trimmedPhone = phone.trim()
                    val phoneDigits = trimmedPhone.removePrefix("+")

                    when {
                        trimmedPhone.isNotEmpty() && (
                            trimmedPhone.length > 30 ||
                                phoneDigits.isEmpty() ||
                                !phoneDigits.all { it.isDigit() }
                            ) -> {
                            validationError = "Invalid phone number"
                        }

                        newPassword.isNotEmpty() &&
                            (newPassword.length > 30 || newPassword.contains('/')) -> {
                            validationError = "Password must be 1–30 chars and cannot contain '/'"
                        }

                        pollsInt == null || pollsInt !in 1..300 -> {
                            validationError = "Polls must be between 1 and 300"
                        }

                        minutesInt == null || minutesInt !in 1..1440 -> {
                            validationError = "Interval must be between 1 and 1440 minutes"
                        }

                        keepInt == null || keepInt !in 1..100 -> {
                            validationError = "Keep SMS count must be between 1 and 100"
                        }

                        else -> {
                            val update = buildConfigUpdate(
                                trimmedPhone = trimmedPhone,
                                newPassword = newPassword,
                                polls = pollsInt,
                                checkPeriodSeconds = minutesInt * 60,
                                debugAlerts = debugAlerts,
                                batteryAlerts = batteryAlerts,
                                callOnPower = callOnPower,
                                detectParking = detectParking,
                                keepNSms = keepInt,
                            )
                            pendingSendConfig = update to PendingConfigChange(
                                newPassword = newPassword.ifEmpty { null },
                                newPhoneNumber = trimmedPhone,
                            )
                        }
                    }
                },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("Send config to device")
            }
        }
    }
}

@Composable
private fun ConfigToggleRow(
    label: String,
    checked: Boolean,
    subtitle: String? = null,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(text = label, style = MaterialTheme.typography.bodyMedium)
            if (subtitle != null) {
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

internal fun buildConfigUpdate(
    trimmedPhone: String,
    newPassword: String,
    polls: Int,
    checkPeriodSeconds: Int,
    debugAlerts: Boolean,
    batteryAlerts: Boolean,
    callOnPower: Boolean,
    detectParking: Boolean,
    keepNSms: Int,
): ConfigUpdate = configUpdate {
    this.phoneNumber = trimmedPhone
    if (newPassword.isNotEmpty()) {
        this.smsPassword = newPassword
    }
    this.locatorPollCount = polls
    this.checkPeriodSeconds = checkPeriodSeconds
    this.debugAlerts = debugAlerts
    this.batteryAlerts = batteryAlerts
    this.callOnPower = callOnPower
    this.detectParking = detectParking
    this.keepNSms = keepNSms
}

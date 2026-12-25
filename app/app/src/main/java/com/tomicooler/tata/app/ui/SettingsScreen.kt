package com.tomicooler.tata.app.ui

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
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
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Contacts
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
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
import androidx.core.content.ContextCompat
import com.tomicooler.tata.app.BuildConfig
import com.tomicooler.tata.app.R
import com.tomicooler.tata.app.data.DEFAULT_SMS_PASSWORD
import com.tomicooler.tata.app.data.DeviceSaveResult
import com.tomicooler.tata.app.data.DeviceState
import com.tomicooler.tata.app.data.MAX_DEVICES
import com.tomicooler.tata.app.data.PhoneLocationProvider
import com.tomicooler.tata.app.data.TataUiState

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(
    state: TataUiState,
    onSelectDevice: (String) -> Unit,
    onAddDevice: (name: String, phone: String, password: String, onResult: (DeviceSaveResult) -> Unit) -> Unit,
    onUpdateDevice: (
        deviceId: String,
        name: String,
        phone: String,
        password: String,
        onResult: (DeviceSaveResult) -> Unit,
    ) -> Unit,
    onDeleteDevice: (String) -> Unit,
    onOpenDeviceConfig: () -> Unit,
    onBack: () -> Unit,
) {
    val context = LocalContext.current
    val selectedDevice = state.selectedDevice

    var isAddingNew by remember { mutableStateOf(state.devices.isEmpty()) }
    var devicePendingDelete by remember { mutableStateOf<DeviceState?>(null) }
    var validationError by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(state.devices.isEmpty()) {
        if (state.devices.isEmpty()) {
            isAddingNew = true
        }
    }

    val editingDevice = if (isAddingNew) null else selectedDevice

    var name by remember(isAddingNew, editingDevice?.id, editingDevice?.name) {
        mutableStateOf(editingDevice?.name.orEmpty())
    }
    var phone by remember(isAddingNew, editingDevice?.id, editingDevice?.pairPhoneNumber) {
        mutableStateOf(editingDevice?.pairPhoneNumber.orEmpty())
    }
    var password by remember(isAddingNew, editingDevice?.id, editingDevice?.smsPassword) {
        mutableStateOf(editingDevice?.smsPassword ?: DEFAULT_SMS_PASSWORD)
    }

    val pickContactPhone = rememberContactPhonePicker { picked ->
        phone = picked.phoneNumber
        if (name.isBlank() && !picked.displayName.isNullOrBlank()) {
            name = picked.displayName
        }
        validationError = null
    }

    val requiredPermissions = remember {
        buildList {
            add(Manifest.permission.RECEIVE_SMS)
            add(Manifest.permission.SEND_SMS)
            add(Manifest.permission.ACCESS_COARSE_LOCATION)
            add(Manifest.permission.ACCESS_FINE_LOCATION)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                add(Manifest.permission.POST_NOTIFICATIONS)
            }
        }
    }

    var permissionVersion by remember { mutableStateOf(0) }
    val permissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions(),
    ) {
        permissionVersion++
    }

    val allGranted = remember(permissionVersion) {
        val smsAndNotificationsGranted = buildList {
            add(Manifest.permission.RECEIVE_SMS)
            add(Manifest.permission.SEND_SMS)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                add(Manifest.permission.POST_NOTIFICATIONS)
            }
        }.all { perm ->
            ContextCompat.checkSelfPermission(context, perm) == PackageManager.PERMISSION_GRANTED
        }
        smsAndNotificationsGranted && PhoneLocationProvider.hasLocationPermission(context)
    }

    devicePendingDelete?.let { target ->
        AlertDialog(
            onDismissRequest = { devicePendingDelete = null },
            title = { Text(stringResource(R.string.delete_device_title)) },
            text = {
                Text(
                    "Remove \"${target.name}\" (${target.pairPhoneNumber}) and its saved location data?",
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        onDeleteDevice(target.id)
                        devicePendingDelete = null
                        validationError = null
                    },
                ) {
                    Text(
                        text = stringResource(R.string.delete_device),
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            },
            dismissButton = {
                TextButton(onClick = { devicePendingDelete = null }) {
                    Text("Cancel")
                }
            },
        )
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.settings_title)) },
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
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            // Devices header + Add button
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "Devices (${state.devices.size}/$MAX_DEVICES)",
                    style = MaterialTheme.typography.titleMedium,
                )
                FilledTonalButton(
                    onClick = {
                        isAddingNew = true
                        validationError = null
                    },
                    enabled = state.canAddDevice && !isAddingNew,
                ) {
                    Icon(imageVector = Icons.Default.Add, contentDescription = null)
                    Text("  ${stringResource(R.string.add_device)}")
                }
            }

            if (state.devices.isNotEmpty()) {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    state.devices.forEach { device ->
                        val isSelected = !isAddingNew && device.id == selectedDevice?.id
                        OutlinedCard(
                            border = BorderStroke(
                                width = if (isSelected) 2.dp else 1.dp,
                                color = if (isSelected) {
                                    MaterialTheme.colorScheme.primary
                                } else {
                                    MaterialTheme.colorScheme.outlineVariant
                                },
                            ),
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable {
                                    isAddingNew = false
                                    validationError = null
                                    onSelectDevice(device.id)
                                },
                        ) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 8.dp, vertical = 6.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                RadioButton(
                                    selected = isSelected,
                                    onClick = {
                                        isAddingNew = false
                                        validationError = null
                                        onSelectDevice(device.id)
                                    },
                                )
                                Column(
                                    modifier = Modifier
                                        .weight(1f)
                                        .padding(horizontal = 4.dp),
                                ) {
                                    Text(
                                        text = device.name,
                                        style = MaterialTheme.typography.titleSmall,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Text(
                                        text = device.pairPhoneNumber,
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                IconButton(
                                    onClick = { devicePendingDelete = device },
                                ) {
                                    Icon(
                                        imageVector = Icons.Default.Delete,
                                        contentDescription = stringResource(R.string.delete_device),
                                        tint = MaterialTheme.colorScheme.error,
                                    )
                                }
                            }
                        }
                    }
                }
            }

            if (!state.canAddDevice) {
                Text(
                    text = "Maximum of $MAX_DEVICES devices reached. Delete a device to add another.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            HorizontalDivider()

            // Device add/edit form
            Text(
                text = if (isAddingNew) {
                    stringResource(R.string.add_device)
                } else {
                    "Device settings"
                },
                style = MaterialTheme.typography.titleSmall,
            )

            if (validationError != null) {
                Card(
                    colors = CardDefaults.cardColors(
                        containerColor = MaterialTheme.colorScheme.errorContainer,
                    ),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = validationError.orEmpty(),
                        color = MaterialTheme.colorScheme.onErrorContainer,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(12.dp),
                    )
                }
            }

            OutlinedTextField(
                value = name,
                onValueChange = {
                    name = it
                    validationError = null
                },
                label = { Text(stringResource(R.string.device_name_label)) },
                placeholder = { Text("My Car") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )

            OutlinedTextField(
                value = phone,
                onValueChange = {
                    phone = it
                    validationError = null
                },
                label = { Text("Tracker SIM phone number") },
                placeholder = { Text("+36301234567") },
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
                value = password,
                onValueChange = { password = it },
                label = { Text("SMS command password") },
                visualTransformation = PasswordVisualTransformation(),
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )

            if (isAddingNew) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (state.devices.isNotEmpty()) {
                        OutlinedButton(
                            onClick = {
                                isAddingNew = false
                                validationError = null
                            },
                            modifier = Modifier.weight(1f),
                        ) {
                            Text("Cancel")
                        }
                    }
                    Button(
                        onClick = {
                            onAddDevice(name, phone, password) { result ->
                                when (result) {
                                    is DeviceSaveResult.Success -> {
                                        validationError = null
                                        isAddingNew = false
                                    }

                                    else -> {
                                        validationError = saveErrorMessage(result)
                                    }
                                }
                            }
                        },
                        enabled = state.canAddDevice,
                        modifier = Modifier.weight(1f),
                    ) {
                        Text(stringResource(R.string.add_device))
                    }
                }
            } else if (editingDevice != null) {
                Button(
                    onClick = {
                        onUpdateDevice(editingDevice.id, name, phone, password) { result ->
                            validationError = when (result) {
                                is DeviceSaveResult.Success -> null
                                else -> saveErrorMessage(result)
                            }
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text("Save device")
                }

                OutlinedButton(
                    onClick = onOpenDeviceConfig,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Icon(imageVector = Icons.Default.Tune, contentDescription = null)
                    Text("  Configure \"${editingDevice.name}\" (SMS)")
                }
            }

            HorizontalDivider()

            Card(modifier = Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = if (allGranted) {
                            "SMS, location & notification permissions granted"
                        } else {
                            "Permissions required"
                        },
                        style = MaterialTheme.typography.titleSmall,
                    )
                    if (!allGranted) {
                        Text(
                            text = "On Android 13+, sideloaded APKs must allow restricted settings in App info before granting SMS permissions.",
                            style = MaterialTheme.typography.bodySmall,
                        )
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(
                                onClick = {
                                    permissionLauncher.launch(requiredPermissions.toTypedArray())
                                },
                            ) {
                                Text("Grant")
                            }
                            OutlinedButton(
                                onClick = {
                                    val intent = Intent(
                                        Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                                        Uri.fromParts("package", context.packageName, null),
                                    )
                                    context.startActivity(intent)
                                },
                            ) {
                                Text("App info")
                            }
                        }
                    }
                }
            }

            Text(
                text = "tATA v${BuildConfig.VERSION_NAME}",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

private fun saveErrorMessage(result: DeviceSaveResult): String = when (result) {
    DeviceSaveResult.EmptyName -> "Device name is required"
    DeviceSaveResult.DuplicateName -> "A device with this name already exists"
    DeviceSaveResult.EmptyPhone -> "Tracker phone number is required"
    DeviceSaveResult.InvalidPhone -> "Invalid phone number"
    DeviceSaveResult.DuplicatePhone -> "A device with this phone number already exists"
    DeviceSaveResult.LimitReached -> "Maximum of $MAX_DEVICES devices reached"
    DeviceSaveResult.NotFound -> "Device no longer exists"
    is DeviceSaveResult.Success -> ""
}

package com.tomicooler.tata.app.ui

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.text.format.DateUtils
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PhoneCallback
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.DarkMode
import androidx.compose.material.icons.filled.DirectionsCar
import androidx.compose.material.icons.filled.LightMode
import androidx.compose.material.icons.filled.LocalParking
import androidx.compose.material.icons.filled.MyLocation
import androidx.compose.material.icons.filled.Navigation
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ElevatedCard
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilledIconToggleButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.tomicooler.tata.app.R
import com.tomicooler.tata.app.data.CarState
import com.tomicooler.tata.app.data.DeviceState
import com.tomicooler.tata.app.data.INITIAL_PHONE_RADIUS_METERS
import com.tomicooler.tata.app.data.ParkState
import com.tomicooler.tata.app.data.PhoneCoordinates
import com.tomicooler.tata.app.data.PhoneLocationProvider
import com.tomicooler.tata.app.data.TataUiState
import kotlinx.coroutines.launch
import org.maplibre.android.annotations.MarkerOptions
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.geometry.LatLngBounds
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style
import org.maplibre.android.style.layers.CircleLayer
import org.maplibre.android.style.layers.FillLayer
import org.maplibre.android.style.layers.LineLayer
import org.maplibre.android.style.layers.PropertyFactory.circleColor
import org.maplibre.android.style.layers.PropertyFactory.circleOpacity
import org.maplibre.android.style.layers.PropertyFactory.circleRadius
import org.maplibre.android.style.layers.PropertyFactory.circleStrokeColor
import org.maplibre.android.style.layers.PropertyFactory.circleStrokeWidth
import org.maplibre.android.style.layers.PropertyFactory.fillColor
import org.maplibre.android.style.layers.PropertyFactory.fillOpacity
import org.maplibre.android.style.layers.PropertyFactory.lineColor
import org.maplibre.android.style.layers.PropertyFactory.lineOpacity
import org.maplibre.android.style.layers.PropertyFactory.lineWidth
import org.maplibre.android.style.sources.GeoJsonSource
import org.maplibre.geojson.FeatureCollection
import org.maplibre.geojson.Point
import org.maplibre.geojson.Polygon
import kotlin.math.asin
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.sin

private const val MAPLIBRE_STYLE_LIGHT_URL = "https://tiles.openfreemap.org/styles/liberty"
private const val MAPLIBRE_STYLE_DARK_URL = "https://tiles.openfreemap.org/styles/dark"
private const val DEFAULT_ZOOM = 15.0
private const val FALLBACK_PHONE_ZOOM = 11.5
private const val PHONE_LOCATION_SOURCE_ID = "phone-location-source"
private const val PHONE_LOCATION_HALO_LAYER_ID = "phone-location-halo-layer"
private const val PHONE_LOCATION_DOT_LAYER_ID = "phone-location-dot-layer"
private const val CAR_ACCURACY_SOURCE_ID = "car-accuracy-source"
private const val CAR_ACCURACY_FILL_LAYER_ID = "car-accuracy-fill-layer"
private const val CAR_ACCURACY_LINE_LAYER_ID = "car-accuracy-line-layer"
private const val PARK_ACCURACY_SOURCE_ID = "park-accuracy-source"
private const val PARK_ACCURACY_FILL_LAYER_ID = "park-accuracy-fill-layer"
private const val PARK_ACCURACY_LINE_LAYER_ID = "park-accuracy-line-layer"

@Composable
fun MapScreen(
    state: TataUiState,
    onSelectDevice: (String) -> Unit,
    onSetMapDarkTheme: (Boolean) -> Unit,
    onToggleService: () -> Unit,
    onTogglePark: () -> Unit,
    onRefresh: () -> Unit,
    onCallMe: () -> Unit,
    onOpenSettings: () -> Unit,
) {
    val context = LocalContext.current
    val coroutineScope = rememberCoroutineScope()
    var mapRef by remember { mutableStateOf<MapLibreMap?>(null) }
    val selectedDevice = state.selectedDevice
    val hasDevice = selectedDevice != null
    val isMapDark = state.mapDarkTheme ?: isSystemInDarkTheme()
    val mapStyleUrl = if (isMapDark) MAPLIBRE_STYLE_DARK_URL else MAPLIBRE_STYLE_LIGHT_URL

    var hasLocationPermission by remember {
        mutableStateOf(PhoneLocationProvider.hasLocationPermission(context))
    }
    var phoneLocation by remember { mutableStateOf<PhoneCoordinates?>(null) }
    var locationLookupDone by remember { mutableStateOf(false) }
    var pendingGoToMyLocation by remember { mutableStateOf(false) }

    var pendingCenterDeviceId by remember { mutableStateOf<String?>(null) }
    var pendingCenterSeq by remember { mutableIntStateOf(0) }
    var pendingDirectCallNumber by remember { mutableStateOf<String?>(null) }
    var pendingSmsConfirmation by remember { mutableStateOf<PendingMapSmsAction?>(null) }

    pendingSmsConfirmation?.let { pending ->
        val deviceLabel = selectedDevice?.name?.ifBlank { null }
            ?: stringResource(R.string.car_marker_title)
        AlertDialog(
            onDismissRequest = { pendingSmsConfirmation = null },
            title = { Text(pending.title) },
            text = { Text(pending.message(deviceLabel)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        pendingSmsConfirmation = null
                        when (pending) {
                            PendingMapSmsAction.EnableService,
                            PendingMapSmsAction.DisableService,
                            -> onToggleService()
                            PendingMapSmsAction.EnablePark,
                            PendingMapSmsAction.DisablePark,
                            -> onTogglePark()
                            PendingMapSmsAction.Refresh -> onRefresh()
                            PendingMapSmsAction.CallMe -> onCallMe()
                        }
                    },
                ) {
                    Text(stringResource(R.string.confirm_send_sms))
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingSmsConfirmation = null }) {
                    Text(stringResource(R.string.cancel))
                }
            },
        )
    }

    fun animateToPhoneLocation(coords: PhoneCoordinates) {
        mapRef?.animateCamera(
            CameraUpdateFactory.newLatLngZoom(
                LatLng(coords.latitude, coords.longitude),
                DEFAULT_ZOOM,
            ),
        )
    }

    fun startPhoneCall(phoneNumber: String, direct: Boolean) {
        val action = if (direct) Intent.ACTION_CALL else Intent.ACTION_DIAL
        val intent = Intent(action, Uri.parse("tel:${Uri.encode(phoneNumber)}"))
        try {
            context.startActivity(intent)
        } catch (_: ActivityNotFoundException) {
            Toast.makeText(context, "No phone app available", Toast.LENGTH_SHORT).show()
        }
    }

    val callPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        val number = pendingDirectCallNumber ?: return@rememberLauncherForActivityResult
        pendingDirectCallNumber = null
        startPhoneCall(number, direct = granted)
    }

    val locationPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions(),
    ) {
        val granted = PhoneLocationProvider.hasLocationPermission(context)
        hasLocationPermission = granted
        if (!granted) {
            locationLookupDone = true
            if (pendingGoToMyLocation) {
                pendingGoToMyLocation = false
                Toast.makeText(
                    context,
                    "Location permission is required to show your location",
                    Toast.LENGTH_SHORT,
                ).show()
            }
        }
    }

    LaunchedEffect(Unit) {
        if (!hasLocationPermission) {
            locationPermissionLauncher.launch(
                arrayOf(
                    Manifest.permission.ACCESS_COARSE_LOCATION,
                    Manifest.permission.ACCESS_FINE_LOCATION,
                ),
            )
        }
    }

    LaunchedEffect(hasLocationPermission) {
        if (hasLocationPermission) {
            val cached = PhoneLocationProvider.getLastKnownLocation(context)
            if (cached != null) {
                phoneLocation = cached
                locationLookupDone = true
                if (pendingGoToMyLocation) {
                    pendingGoToMyLocation = false
                    animateToPhoneLocation(cached)
                }
            } else {
                launch {
                    val current = PhoneLocationProvider.getCurrentLocation(context)
                    if (current != null) {
                        phoneLocation = current
                        if (pendingGoToMyLocation) {
                            pendingGoToMyLocation = false
                            animateToPhoneLocation(current)
                        }
                    } else if (pendingGoToMyLocation) {
                        pendingGoToMyLocation = false
                        Toast.makeText(
                            context,
                            "Current location unavailable",
                            Toast.LENGTH_SHORT,
                        ).show()
                    }
                    locationLookupDone = true
                }
            }

            PhoneLocationProvider.locationUpdates(context).collect { coords ->
                phoneLocation = coords
                locationLookupDone = true
                if (pendingGoToMyLocation) {
                    pendingGoToMyLocation = false
                    animateToPhoneLocation(coords)
                }
            }
        }
    }

    Box(modifier = Modifier.fillMaxSize()) {
        val baseCarTitle = selectedDevice?.name?.ifBlank { null }
            ?: stringResource(R.string.car_marker_title)
        val carTitle = if (selectedDevice?.carLocation?.isCellEstimate == true) {
            "$baseCarTitle (cell)"
        } else {
            baseCarTitle
        }
        MapLibreContainer(
            styleUrl = if (state.isLoaded) mapStyleUrl else null,
            selectedDeviceId = selectedDevice?.id,
            carLocation = selectedDevice?.carLocation,
            parkLocation = selectedDevice?.parkLocation,
            carTitle = carTitle,
            parkTitle = stringResource(R.string.park_marker_title),
            phoneLocation = phoneLocation,
            locationLookupDone = locationLookupDone,
            pendingCenterDeviceId = pendingCenterDeviceId,
            pendingCenterSeq = pendingCenterSeq,
            onDeviceCentered = { pendingCenterDeviceId = null },
            onMapReady = { mapRef = it },
        )

        // Top overlay: Device selector with + button on row 1, Service/Park toggles & Refresh on row 2
        Column(
            modifier = Modifier
                .align(Alignment.TopCenter)
                .fillMaxWidth()
                .statusBarsPadding()
                .padding(horizontal = 12.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            DeviceSelectorBar(
                devices = state.devices,
                selectedDevice = selectedDevice,
                onSelectDevice = { deviceId ->
                    pendingCenterDeviceId = deviceId
                    pendingCenterSeq++
                    onSelectDevice(deviceId)
                },
                onManageDevices = onOpenSettings,
                modifier = Modifier.fillMaxWidth(),
            )

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.Top,
            ) {
                Surface(
                    shape = RoundedCornerShape(12.dp),
                    shadowElevation = 4.dp,
                    border = BorderStroke(
                        width = 1.dp,
                        color = MaterialTheme.colorScheme.outline.copy(alpha = 0.35f),
                    ),
                    color = MaterialTheme.colorScheme.surface.copy(alpha = 0.96f),
                ) {
                    Row(
                        modifier = Modifier.padding(4.dp),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        val serviceEnabled = selectedDevice?.serviceEnabled == true
                        val serviceDescription = stringResource(R.string.map_service)
                        FilledIconToggleButton(
                            checked = serviceEnabled,
                            enabled = hasDevice,
                            onCheckedChange = {
                                pendingSmsConfirmation = if (serviceEnabled) {
                                    PendingMapSmsAction.DisableService
                                } else {
                                    PendingMapSmsAction.EnableService
                                }
                            },
                            shape = RoundedCornerShape(10.dp),
                            colors = IconButtonDefaults.filledIconToggleButtonColors(
                                containerColor = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.55f),
                                contentColor = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.65f),
                                checkedContainerColor = MaterialTheme.colorScheme.primary,
                                checkedContentColor = MaterialTheme.colorScheme.onPrimary,
                                disabledContainerColor = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.35f),
                                disabledContentColor = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.30f),
                            ),
                            modifier = Modifier.semantics {
                                contentDescription = serviceDescription
                            },
                        ) {
                            Text(
                                text = "S",
                                fontSize = 18.sp,
                                fontWeight = if (serviceEnabled) FontWeight.ExtraBold else FontWeight.Medium,
                            )
                        }
                        val hasPark = selectedDevice?.parkLocation != null
                        val parkToggleEnabled = canTogglePark(selectedDevice)
                        FilledIconToggleButton(
                            checked = hasPark,
                            enabled = parkToggleEnabled,
                            onCheckedChange = {
                                pendingSmsConfirmation = if (hasPark) {
                                    PendingMapSmsAction.DisablePark
                                } else {
                                    PendingMapSmsAction.EnablePark
                                }
                            },
                            shape = RoundedCornerShape(10.dp),
                            colors = IconButtonDefaults.filledIconToggleButtonColors(
                                containerColor = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.55f),
                                contentColor = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.65f),
                                checkedContainerColor = MaterialTheme.colorScheme.secondary,
                                checkedContentColor = MaterialTheme.colorScheme.onSecondary,
                                disabledContainerColor = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.35f),
                                disabledContentColor = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.30f),
                            ),
                        ) {
                            Icon(
                                imageVector = Icons.Default.LocalParking,
                                contentDescription = stringResource(R.string.map_parking),
                            )
                        }
                    }
                }

                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    FloatingMapIconButton(
                        icon = if (isMapDark) Icons.Default.LightMode else Icons.Default.DarkMode,
                        contentDescription = stringResource(
                            if (isMapDark) R.string.map_switch_light else R.string.map_switch_dark,
                        ),
                        onClick = { onSetMapDarkTheme(!isMapDark) },
                    )
                    FloatingMapIconButton(
                        icon = Icons.Default.MyLocation,
                        contentDescription = stringResource(R.string.map_my_location),
                        onClick = {
                            if (!hasLocationPermission) {
                                pendingGoToMyLocation = true
                                locationPermissionLauncher.launch(
                                    arrayOf(
                                        Manifest.permission.ACCESS_COARSE_LOCATION,
                                        Manifest.permission.ACCESS_FINE_LOCATION,
                                    ),
                                )
                            } else {
                                val known = phoneLocation
                                if (known != null) {
                                    animateToPhoneLocation(known)
                                } else {
                                    coroutineScope.launch {
                                        val current = PhoneLocationProvider.getCurrentLocation(context)
                                        if (current != null) {
                                            phoneLocation = current
                                            animateToPhoneLocation(current)
                                        } else {
                                            Toast.makeText(
                                                context,
                                                "Current location unavailable",
                                                Toast.LENGTH_SHORT,
                                            ).show()
                                        }
                                    }
                                }
                            }
                        },
                    )
                    Spacer(modifier = Modifier.height(12.dp))
                    FloatingMapIconButton(
                        icon = Icons.Default.Refresh,
                        contentDescription = stringResource(R.string.map_refresh),
                        enabled = hasDevice,
                        onClick = { pendingSmsConfirmation = PendingMapSmsAction.Refresh },
                    )
                }
            }
        }

        // Bottom-left: Status chip + action bar (Navigate, Center Car, Center Park, Call Me, Call)
        Column(
            modifier = Modifier
                .align(Alignment.BottomStart)
                .navigationBarsPadding()
                .padding(start = 12.dp, bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            StatusCard(device = selectedDevice)

            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FloatingMapIconButton(
                    icon = Icons.Default.Navigation,
                    contentDescription = stringResource(R.string.map_navigate),
                    enabled = selectedDevice?.carLocation != null,
                    onClick = {
                        val car = selectedDevice?.carLocation ?: return@FloatingMapIconButton
                        val label = Uri.encode(selectedDevice.name.ifBlank { "Car" })
                        val uri = Uri.parse(
                            "geo:${car.latitude},${car.longitude}?q=${car.latitude},${car.longitude}($label)",
                        )
                        try {
                            context.startActivity(Intent(Intent.ACTION_VIEW, uri))
                        } catch (_: ActivityNotFoundException) {
                            Toast.makeText(context, "No maps app available", Toast.LENGTH_SHORT).show()
                        }
                    },
                )
                FloatingMapIconButton(
                    icon = Icons.Default.DirectionsCar,
                    contentDescription = stringResource(R.string.map_car),
                    enabled = selectedDevice?.carLocation != null,
                    onClick = {
                        val car = selectedDevice?.carLocation ?: return@FloatingMapIconButton
                        mapRef?.animateCamera(
                            CameraUpdateFactory.newLatLngZoom(
                                LatLng(car.latitude, car.longitude),
                                DEFAULT_ZOOM,
                            ),
                        )
                    },
                )
                FloatingMapIconButton(
                    icon = Icons.Default.LocalParking,
                    contentDescription = stringResource(R.string.map_park),
                    enabled = selectedDevice?.parkLocation != null,
                    onClick = {
                        val park = selectedDevice?.parkLocation ?: return@FloatingMapIconButton
                        mapRef?.animateCamera(
                            CameraUpdateFactory.newLatLngZoom(
                                LatLng(park.latitude, park.longitude),
                                DEFAULT_ZOOM,
                            ),
                        )
                    },
                )
                FloatingMapIconButton(
                    icon = Icons.AutoMirrored.Filled.PhoneCallback,
                    contentDescription = stringResource(R.string.map_call_me),
                    enabled = hasDevice,
                    onClick = { pendingSmsConfirmation = PendingMapSmsAction.CallMe },
                )
                FloatingMapIconButton(
                    icon = Icons.Default.Call,
                    contentDescription = stringResource(R.string.map_call_device),
                    enabled = selectedDevice?.pairPhoneNumber?.isNotBlank() == true,
                    onClick = {
                        val number = selectedDevice?.pairPhoneNumber?.trim()
                            ?.ifEmpty { null } ?: return@FloatingMapIconButton
                        val hasCallPerm = ContextCompat.checkSelfPermission(
                            context,
                            Manifest.permission.CALL_PHONE,
                        ) == PackageManager.PERMISSION_GRANTED
                        if (hasCallPerm) {
                            startPhoneCall(number, direct = true)
                        } else {
                            pendingDirectCallNumber = number
                            callPermissionLauncher.launch(Manifest.permission.CALL_PHONE)
                        }
                    },
                )
            }
        }
    }
}

private enum class PendingMapSmsAction(val title: String) {
    EnableService("Enable service?"),
    DisableService("Disable service?"),
    EnablePark("Enable park zone?"),
    DisablePark("Clear park zone?"),
    Refresh("Refresh location?"),
    CallMe("Request callback?"),
    ;

    fun message(deviceName: String): String = when (this) {
        EnableService -> "Send an SMS to \"$deviceName\" to enable background tracking service? (1 SMS)"
        DisableService -> "Send an SMS to \"$deviceName\" to disable background tracking service? (1 SMS)"
        EnablePark -> "Send an SMS to \"$deviceName\" to set the current location as the parked zone? (1 SMS)"
        DisablePark -> "Send an SMS to \"$deviceName\" to clear the parked zone? (1 SMS)"
        Refresh -> "Send an SMS to \"$deviceName\" to request a location refresh? (1 SMS)"
        CallMe -> "Send an SMS to \"$deviceName\" to ask it to call you back? (1 SMS)"
    }
}

internal fun canTogglePark(device: DeviceState?): Boolean {
    if (device == null) return false
    if (device.parkLocation != null) return true
    val car = device.carLocation ?: return false
    return !car.isCellEstimate
}

@Composable
private fun DeviceSelectorBar(
    devices: List<DeviceState>,
    selectedDevice: DeviceState?,
    onSelectDevice: (String) -> Unit,
    onManageDevices: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var expanded by remember { mutableStateOf(false) }

    Box(modifier = modifier) {
        Surface(
            shape = RoundedCornerShape(12.dp),
            shadowElevation = 4.dp,
            color = MaterialTheme.colorScheme.surface.copy(alpha = 0.94f),
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp),
        ) {
            if (devices.isEmpty()) {
                Row(
                    modifier = Modifier
                        .fillMaxSize()
                        .clickable { onManageDevices() }
                        .padding(horizontal = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Default.DirectionsCar,
                        contentDescription = stringResource(R.string.select_device),
                        tint = MaterialTheme.colorScheme.primary,
                    )
                    Text(
                        text = stringResource(R.string.no_devices_prompt),
                        style = MaterialTheme.typography.titleSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Icon(
                        imageVector = Icons.Default.Add,
                        contentDescription = stringResource(R.string.manage_devices),
                        tint = MaterialTheme.colorScheme.primary,
                    )
                }
            } else {
                Row(
                    modifier = Modifier.fillMaxSize(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .clickable { expanded = true }
                            .padding(start = 12.dp, end = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Default.DirectionsCar,
                            contentDescription = stringResource(R.string.select_device),
                            tint = MaterialTheme.colorScheme.primary,
                        )
                        Text(
                            text = selectedDevice?.name.orEmpty(),
                            style = MaterialTheme.typography.titleSmall,
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        Icon(
                            imageVector = Icons.Default.ArrowDropDown,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }

                    VerticalDivider(
                        modifier = Modifier.padding(vertical = 10.dp),
                        color = MaterialTheme.colorScheme.outlineVariant,
                    )

                    IconButton(onClick = onManageDevices) {
                        Icon(
                            imageVector = Icons.Default.Add,
                            contentDescription = stringResource(R.string.manage_devices),
                            tint = MaterialTheme.colorScheme.primary,
                        )
                    }
                }
            }
        }

        DropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false },
        ) {
            devices.forEach { device ->
                val isSelected = device.id == selectedDevice?.id
                DropdownMenuItem(
                    text = {
                        Column {
                            Text(
                                text = device.name,
                                style = MaterialTheme.typography.bodyLarge,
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
                    },
                    trailingIcon = {
                        if (isSelected) {
                            Icon(
                                imageVector = Icons.Default.Check,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                            )
                        }
                    },
                    onClick = {
                        expanded = false
                        onSelectDevice(device.id)
                    },
                )
            }
            HorizontalDivider()
            DropdownMenuItem(
                text = { Text(stringResource(R.string.manage_devices)) },
                leadingIcon = {
                    Icon(
                        imageVector = Icons.Default.Add,
                        contentDescription = null,
                    )
                },
                onClick = {
                    expanded = false
                    onManageDevices()
                },
            )
        }
    }
}

@Composable
private fun FloatingMapIconButton(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    contentDescription: String,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    Surface(
        shape = RoundedCornerShape(12.dp),
        shadowElevation = if (enabled) 4.dp else 2.dp,
        border = BorderStroke(
            width = 1.dp,
            color = if (enabled) {
                MaterialTheme.colorScheme.outline.copy(alpha = 0.35f)
            } else {
                MaterialTheme.colorScheme.outline.copy(alpha = 0.25f)
            },
        ),
        color = if (enabled) {
            MaterialTheme.colorScheme.surface.copy(alpha = 0.96f)
        } else {
            MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.92f)
        },
        modifier = Modifier.size(48.dp),
    ) {
        FilledIconButton(
            onClick = onClick,
            enabled = enabled,
            modifier = Modifier.fillMaxSize(),
            shape = RoundedCornerShape(12.dp),
            colors = IconButtonDefaults.filledIconButtonColors(
                containerColor = MaterialTheme.colorScheme.surface.copy(alpha = 0.96f),
                contentColor = MaterialTheme.colorScheme.onSurface,
                disabledContainerColor = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.92f),
                disabledContentColor = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.6f),
            ),
        ) {
            Icon(imageVector = icon, contentDescription = contentDescription)
        }
    }
}

@Composable
private fun StatusCard(device: DeviceState?, modifier: Modifier = Modifier) {
    if (device == null) return
    val hasContent = device.carLocation != null ||
        device.pendingStatusMessage != null ||
        device.lastUpdateMs > 0L
    if (!hasContent) return

    ElevatedCard(modifier = modifier) {
        Column(
            modifier = Modifier
                .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.92f))
                .padding(horizontal = 12.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            device.carLocation?.let { car ->
                val pct = (car.battery * 100f).toInt().coerceIn(0, 100)
                val acc = car.accuracyMeters.toInt()
                val suffix = if (car.isCellEstimate) " (cell)" else ""
                Text(
                    text = "Battery $pct% · ±${acc}m$suffix",
                    style = MaterialTheme.typography.labelLarge,
                )
            }
            if (device.lastUpdateMs > 0L) {
                val rel = DateUtils.getRelativeTimeSpanString(device.lastUpdateMs)
                Text(
                    text = "Updated $rel",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            device.pendingStatusMessage?.let { msg ->
                Text(
                    text = msg,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
        }
    }
}

@Suppress("DEPRECATION")
@Composable
private fun MapLibreContainer(
    styleUrl: String?,
    selectedDeviceId: String?,
    carLocation: CarState?,
    parkLocation: ParkState?,
    carTitle: String,
    parkTitle: String,
    phoneLocation: PhoneCoordinates?,
    locationLookupDone: Boolean,
    pendingCenterDeviceId: String?,
    pendingCenterSeq: Int,
    onDeviceCentered: () -> Unit,
    onMapReady: (MapLibreMap?) -> Unit,
) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    // MapLibre requires onCreate() to run before getMapAsync().
    val mapView = remember { MapView(context).apply { onCreate(null) } }
    var map by remember { mutableStateOf<MapLibreMap?>(null) }
    var mapStyle by remember { mutableStateOf<Style?>(null) }
    var appliedStyleUrl by remember { mutableStateOf<String?>(null) }
    var initialCameraSet by remember { mutableStateOf(false) }
    var isDestroyed by remember { mutableStateOf(false) }

    DisposableEffect(lifecycleOwner, mapView) {
        var started = false
        var resumed = false

        val observer = LifecycleEventObserver { _, event ->
            if (isDestroyed) return@LifecycleEventObserver
            when (event) {
                Lifecycle.Event.ON_START -> {
                    if (!started) {
                        mapView.onStart()
                        started = true
                    }
                }
                Lifecycle.Event.ON_RESUME -> {
                    if (!started) {
                        mapView.onStart()
                        started = true
                    }
                    if (!resumed) {
                        mapView.onResume()
                        resumed = true
                    }
                }
                Lifecycle.Event.ON_PAUSE -> {
                    if (resumed) {
                        mapView.onPause()
                        resumed = false
                    }
                }
                Lifecycle.Event.ON_STOP -> {
                    if (resumed) {
                        mapView.onPause()
                        resumed = false
                    }
                    if (started) {
                        mapView.onStop()
                        started = false
                    }
                }
                Lifecycle.Event.ON_DESTROY -> {
                    isDestroyed = true
                    mapStyle = null
                    map = null
                    onMapReady(null)
                    if (resumed) {
                        mapView.onPause()
                        resumed = false
                    }
                    if (started) {
                        mapView.onStop()
                        started = false
                    }
                    mapView.onDestroy()
                }
                else -> Unit
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose {
            lifecycleOwner.lifecycle.removeObserver(observer)
            if (!isDestroyed) {
                isDestroyed = true
                mapStyle = null
                map = null
                onMapReady(null)
                if (resumed) {
                    mapView.onPause()
                    resumed = false
                }
                if (started) {
                    mapView.onStop()
                    started = false
                }
                mapView.onDestroy()
            }
        }
    }

    // Load or switch the MapLibre style (light/dark) once DataStore has loaded the saved preference.
    LaunchedEffect(map, styleUrl) {
        val libreMap = map ?: return@LaunchedEffect
        val targetUrl = styleUrl ?: return@LaunchedEffect
        if (isDestroyed || appliedStyleUrl == targetUrl) return@LaunchedEffect
        appliedStyleUrl = targetUrl
        // Clear mapStyle immediately because setStyle() invalidates the previous Style instance.
        mapStyle = null
        libreMap.setStyle(targetUrl) { loadedStyle ->
            if (isDestroyed || !loadedStyle.isFullyLoaded) return@setStyle
            ensureAccuracyCircleLayers(loadedStyle)
            ensurePhoneLocationLayers(loadedStyle)
            mapStyle = loadedStyle
        }
    }

    // Keep the car (blue) and park (green) accuracy circles synced with device state & map style.
    LaunchedEffect(mapStyle, selectedDeviceId, carLocation, parkLocation) {
        val style = mapStyle ?: return@LaunchedEffect
        if (isDestroyed || !style.isFullyLoaded) return@LaunchedEffect
        updateAccuracyCircles(style, carLocation, parkLocation)
    }

    // Keep the Google Maps-style blue dot updated whenever the style or phone location changes.
    LaunchedEffect(mapStyle, phoneLocation) {
        val style = mapStyle ?: return@LaunchedEffect
        val coords = phoneLocation ?: return@LaunchedEffect
        if (isDestroyed || !style.isFullyLoaded) return@LaunchedEffect
        updatePhoneLocationDot(style, coords)
    }

    // On initial app load, zoom to the phone's current location (~5 km radius).
    LaunchedEffect(map, phoneLocation) {
        val libreMap = map ?: return@LaunchedEffect
        val coords = phoneLocation ?: return@LaunchedEffect
        if (!isDestroyed && !initialCameraSet) {
            zoomToPhoneRadius(mapView, libreMap, coords) { isDestroyed }
            initialCameraSet = true
        }
    }

    // If phone location isn't available (permission denied or no fix), fall back to selected device.
    LaunchedEffect(map, locationLookupDone, phoneLocation, carLocation, parkLocation) {
        val libreMap = map ?: return@LaunchedEffect
        if (isDestroyed || initialCameraSet || !locationLookupDone || phoneLocation != null) {
            return@LaunchedEffect
        }
        val target = carLocation?.let { LatLng(it.latitude, it.longitude) }
            ?: parkLocation?.let { LatLng(it.latitude, it.longitude) }
        if (target != null) {
            libreMap.moveCamera(CameraUpdateFactory.newLatLngZoom(target, DEFAULT_ZOOM))
            initialCameraSet = true
        }
    }

    // When the user explicitly selects a device in the dropdown, center on that device's location.
    LaunchedEffect(map, pendingCenterDeviceId, pendingCenterSeq, selectedDeviceId, carLocation, parkLocation) {
        val libreMap = map ?: return@LaunchedEffect
        val targetId = pendingCenterDeviceId ?: return@LaunchedEffect
        if (isDestroyed || selectedDeviceId != targetId) return@LaunchedEffect
        val target = carLocation?.let { LatLng(it.latitude, it.longitude) }
            ?: parkLocation?.let { LatLng(it.latitude, it.longitude) }
        if (target != null) {
            libreMap.animateCamera(CameraUpdateFactory.newLatLngZoom(target, DEFAULT_ZOOM))
            initialCameraSet = true
        }
        onDeviceCentered()
    }

    AndroidView(
        factory = {
            mapView.apply {
                getMapAsync { libreMap ->
                    if (!isDestroyed) {
                        map = libreMap
                        onMapReady(libreMap)
                    }
                }
            }
        },
        update = {
            val libreMap = map ?: return@AndroidView
            val currentStyle = mapStyle
            if (isDestroyed || currentStyle == null || !currentStyle.isFullyLoaded) {
                return@AndroidView
            }
            // Reference selectedDeviceId so switching devices refreshes markers.
            @Suppress("UNUSED_VARIABLE")
            val deviceId = selectedDeviceId
            libreMap.clear()

            parkLocation?.let { park ->
                if (park.latitude.isFinite() && park.longitude.isFinite()) {
                    val center = LatLng(park.latitude, park.longitude)
                    libreMap.addMarker(
                        MarkerOptions()
                            .position(center)
                            .title(parkTitle)
                            .snippet("Radius ${park.accuracyMeters.toInt()} m"),
                    )
                }
            }

            carLocation?.let { car ->
                if (car.latitude.isFinite() && car.longitude.isFinite()) {
                    val pos = LatLng(car.latitude, car.longitude)
                    val pct = (car.battery * 100f).toInt().coerceIn(0, 100)
                    libreMap.addMarker(
                        MarkerOptions()
                            .position(pos)
                            .title(carTitle)
                            .snippet("±${car.accuracyMeters.toInt()} m · Battery $pct%"),
                    )
                }
            }
        },
        modifier = Modifier.fillMaxSize(),
    )
}

private fun ensureAccuracyCircleLayers(style: Style) {
    if (!style.isFullyLoaded) return
    val carBlue = android.graphics.Color.rgb(33, 150, 243)
    val parkGreen = android.graphics.Color.rgb(67, 160, 71)

    if (style.getSource(PARK_ACCURACY_SOURCE_ID) == null) {
        style.addSource(GeoJsonSource(PARK_ACCURACY_SOURCE_ID))
    }
    if (style.getLayer(PARK_ACCURACY_FILL_LAYER_ID) == null) {
        style.addLayer(
            FillLayer(PARK_ACCURACY_FILL_LAYER_ID, PARK_ACCURACY_SOURCE_ID).withProperties(
                fillColor(parkGreen),
                fillOpacity(0.20f),
            ),
        )
    }
    if (style.getLayer(PARK_ACCURACY_LINE_LAYER_ID) == null) {
        style.addLayer(
            LineLayer(PARK_ACCURACY_LINE_LAYER_ID, PARK_ACCURACY_SOURCE_ID).withProperties(
                lineColor(parkGreen),
                lineWidth(2.0f),
                lineOpacity(0.90f),
            ),
        )
    }

    if (style.getSource(CAR_ACCURACY_SOURCE_ID) == null) {
        style.addSource(GeoJsonSource(CAR_ACCURACY_SOURCE_ID))
    }
    if (style.getLayer(CAR_ACCURACY_FILL_LAYER_ID) == null) {
        style.addLayer(
            FillLayer(CAR_ACCURACY_FILL_LAYER_ID, CAR_ACCURACY_SOURCE_ID).withProperties(
                fillColor(carBlue),
                fillOpacity(0.18f),
            ),
        )
    }
    if (style.getLayer(CAR_ACCURACY_LINE_LAYER_ID) == null) {
        style.addLayer(
            LineLayer(CAR_ACCURACY_LINE_LAYER_ID, CAR_ACCURACY_SOURCE_ID).withProperties(
                lineColor(carBlue),
                lineWidth(2.0f),
                lineOpacity(0.85f),
            ),
        )
    }
}

private fun updateAccuracyCircles(
    style: Style,
    carLocation: CarState?,
    parkLocation: ParkState?,
) {
    if (!style.isFullyLoaded) return
    ensureAccuracyCircleLayers(style)
    val parkSource = style.getSourceAs<GeoJsonSource>(PARK_ACCURACY_SOURCE_ID)
    if (parkLocation != null &&
        parkLocation.latitude.isFinite() &&
        parkLocation.longitude.isFinite() &&
        parkLocation.accuracyMeters.isFinite() &&
        parkLocation.accuracyMeters > 0f
    ) {
        parkSource?.setGeoJson(
            circleGeoJsonPolygon(
                center = LatLng(parkLocation.latitude, parkLocation.longitude),
                radiusMeters = parkLocation.accuracyMeters.toDouble(),
            ),
        )
    } else {
        parkSource?.setGeoJson(FeatureCollection.fromFeatures(emptyArray()))
    }

    val carSource = style.getSourceAs<GeoJsonSource>(CAR_ACCURACY_SOURCE_ID)
    if (carLocation != null &&
        carLocation.latitude.isFinite() &&
        carLocation.longitude.isFinite() &&
        carLocation.accuracyMeters.isFinite() &&
        carLocation.accuracyMeters > 0f
    ) {
        carSource?.setGeoJson(
            circleGeoJsonPolygon(
                center = LatLng(carLocation.latitude, carLocation.longitude),
                radiusMeters = carLocation.accuracyMeters.toDouble(),
            ),
        )
    } else {
        carSource?.setGeoJson(FeatureCollection.fromFeatures(emptyArray()))
    }
}

private fun circleGeoJsonPolygon(
    center: LatLng,
    radiusMeters: Double,
    points: Int = 64,
): Polygon {
    val ring = circlePolygon(center, radiusMeters, points).map {
        Point.fromLngLat(it.longitude, it.latitude)
    }
    val closedRing = if (ring.isNotEmpty()) ring + ring.first() else ring
    return Polygon.fromLngLats(listOf(closedRing))
}

private fun ensurePhoneLocationLayers(style: Style) {
    if (!style.isFullyLoaded) return
    if (style.getSource(PHONE_LOCATION_SOURCE_ID) == null) {
        style.addSource(GeoJsonSource(PHONE_LOCATION_SOURCE_ID))
    }
    val googleBlue = android.graphics.Color.rgb(66, 133, 244)
    if (style.getLayer(PHONE_LOCATION_HALO_LAYER_ID) == null) {
        style.addLayer(
            CircleLayer(PHONE_LOCATION_HALO_LAYER_ID, PHONE_LOCATION_SOURCE_ID).withProperties(
                circleRadius(18f),
                circleColor(googleBlue),
                circleOpacity(0.22f),
            ),
        )
    }
    if (style.getLayer(PHONE_LOCATION_DOT_LAYER_ID) == null) {
        style.addLayer(
            CircleLayer(PHONE_LOCATION_DOT_LAYER_ID, PHONE_LOCATION_SOURCE_ID).withProperties(
                circleRadius(7f),
                circleColor(googleBlue),
                circleStrokeWidth(2.5f),
                circleStrokeColor(android.graphics.Color.WHITE),
            ),
        )
    }
}

private fun updatePhoneLocationDot(style: Style, coords: PhoneCoordinates) {
    if (!style.isFullyLoaded) return
    ensurePhoneLocationLayers(style)
    val source = style.getSourceAs<GeoJsonSource>(PHONE_LOCATION_SOURCE_ID) ?: return
    source.setGeoJson(Point.fromLngLat(coords.longitude, coords.latitude))
}

private fun zoomToPhoneRadius(
    mapView: MapView,
    libreMap: MapLibreMap,
    coords: PhoneCoordinates,
    isDestroyed: () -> Boolean,
) {
    val box = PhoneLocationProvider.boundingBoxForRadius(
        latitude = coords.latitude,
        longitude = coords.longitude,
        radiusMeters = INITIAL_PHONE_RADIUS_METERS,
    )
    val bounds = LatLngBounds.Builder()
        .include(LatLng(box.north, box.east))
        .include(LatLng(box.south, box.west))
        .build()

    fun applyZoom() {
        if (isDestroyed() || !mapView.isAttachedToWindow) return
        try {
            if (mapView.width > 0 && mapView.height > 0) {
                libreMap.moveCamera(CameraUpdateFactory.newLatLngBounds(bounds, 0))
            } else {
                libreMap.moveCamera(
                    CameraUpdateFactory.newLatLngZoom(
                        LatLng(coords.latitude, coords.longitude),
                        FALLBACK_PHONE_ZOOM,
                    ),
                )
            }
        } catch (_: Exception) {
        }
    }

    if (mapView.width > 0 && mapView.height > 0) {
        applyZoom()
    } else {
        mapView.post { applyZoom() }
    }
}

private fun circlePolygon(center: LatLng, radiusMeters: Double, points: Int = 64): List<LatLng> {
    if (!center.latitude.isFinite() || !center.longitude.isFinite()) return emptyList()
    val safeRadius = radiusMeters.coerceIn(1.0, 500_000.0)
    val earthRadius = 6_371_000.0
    val latRad = Math.toRadians(center.latitude)
    val lonRad = Math.toRadians(center.longitude)
    val angDist = safeRadius / earthRadius
    return (0 until points).map { i ->
        val bearing = 2.0 * Math.PI * i / points
        val sinLat = (sin(latRad) * cos(angDist) + cos(latRad) * sin(angDist) * cos(bearing))
            .coerceIn(-1.0, 1.0)
        val pLat = asin(sinLat)
        val pLon = lonRad + atan2(
            sin(bearing) * sin(angDist) * cos(latRad),
            cos(angDist) - sin(latRad) * sin(pLat),
        )
        LatLng(Math.toDegrees(pLat), Math.toDegrees(pLon))
    }
}

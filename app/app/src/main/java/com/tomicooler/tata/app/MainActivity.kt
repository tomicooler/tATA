package com.tomicooler.tata.app

import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import com.tomicooler.tata.app.data.NotificationHelper
import com.tomicooler.tata.app.ui.DeviceConfigScreen
import com.tomicooler.tata.app.ui.MainViewModel
import com.tomicooler.tata.app.ui.MapScreen
import com.tomicooler.tata.app.ui.SettingsScreen
import com.tomicooler.tata.app.ui.theme.TataTheme

private object Routes {
    const val MAP = "map"
    const val SETTINGS = "settings"
    const val DEVICE_CONFIG = "device_config"
}

class MainActivity : ComponentActivity() {

    private val viewModel: MainViewModel by viewModels {
        val container = (application as TataApplication).container
        MainViewModel.Factory(container.preferences, container.commandDispatcher)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        NotificationHelper.cancel(this)
        handleNotificationIntent(intent)

        setContent {
            TataTheme {
                val state by viewModel.uiState.collectAsStateWithLifecycle()
                val navController = rememberNavController()

                LaunchedEffect(Unit) {
                    viewModel.toast.collect { message ->
                        Toast.makeText(this@MainActivity, message, Toast.LENGTH_SHORT).show()
                    }
                }

                NavHost(navController = navController, startDestination = Routes.MAP) {
                    composable(Routes.MAP) {
                        MapScreen(
                            state = state,
                            onSelectDevice = viewModel::selectDevice,
                            onSetMapDarkTheme = viewModel::setMapDarkTheme,
                            onToggleService = viewModel::toggleService,
                            onTogglePark = viewModel::togglePark,
                            onRefresh = viewModel::refreshLocation,
                            onCallMe = viewModel::requestCall,
                            onOpenSettings = { navController.navigate(Routes.SETTINGS) },
                        )
                    }
                    composable(Routes.SETTINGS) {
                        SettingsScreen(
                            state = state,
                            onSelectDevice = viewModel::selectDevice,
                            onAddDevice = viewModel::addDevice,
                            onUpdateDevice = viewModel::updateDevice,
                            onDeleteDevice = viewModel::deleteDevice,
                            onOpenDeviceConfig = { navController.navigate(Routes.DEVICE_CONFIG) },
                            onBack = { navController.popBackStack() },
                        )
                    }
                    composable(Routes.DEVICE_CONFIG) {
                        DeviceConfigScreen(
                            device = state.selectedDevice,
                            onFetchConfig = viewModel::fetchDeviceConfig,
                            onSaveConfig = viewModel::sendConfigUpdate,
                            onDismissError = viewModel::clearConfigError,
                            onBack = { navController.popBackStack() },
                        )
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleNotificationIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        NotificationHelper.cancel(this)
    }

    private fun handleNotificationIntent(intent: Intent?) {
        val deviceId = intent?.getStringExtra(NotificationHelper.EXTRA_DEVICE_ID)
        if (!deviceId.isNullOrBlank()) {
            viewModel.selectDevice(deviceId)
        }
    }
}

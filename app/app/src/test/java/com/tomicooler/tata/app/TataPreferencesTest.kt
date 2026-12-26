package com.tomicooler.tata.app

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.Preferences
import com.tomicooler.tata.app.data.BeaconDbClient
import com.tomicooler.tata.app.data.CarState
import com.tomicooler.tata.app.data.CellLocationResult
import com.tomicooler.tata.app.data.DeviceConfigState
import com.tomicooler.tata.app.data.DeviceSaveResult
import com.tomicooler.tata.app.data.DeviceState
import com.tomicooler.tata.app.data.INITIAL_PHONE_RADIUS_METERS
import com.tomicooler.tata.app.data.MAX_DEVICES
import com.tomicooler.tata.app.data.ParkState
import com.tomicooler.tata.app.data.PendingConfigChange
import com.tomicooler.tata.app.data.PhoneLocationProvider
import com.tomicooler.tata.app.data.TataPreferences
import com.tomicooler.tata.app.ui.buildConfigUpdate
import com.tomicooler.tata.app.ui.canTogglePark
import com.tomicooler.tata.app.ui.sanitizePhoneNumber
import com.tomicooler.tata.proto.EventType
import com.tomicooler.tata.proto.carLocation
import com.tomicooler.tata.proto.cellTower
import com.tomicooler.tata.proto.deviceConfig
import com.tomicooler.tata.proto.parkLocation
import com.tomicooler.tata.proto.position
import com.tomicooler.tata.proto.statusUpdate
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

@OptIn(ExperimentalCoroutinesApi::class)
class TataPreferencesTest {

    @get:Rule
    val tempFolder = TemporaryFolder()

    private fun TestScope.createStore(name: String): DataStore<Preferences> =
        PreferenceDataStoreFactory.create(
            scope = CoroutineScope(backgroundScope.coroutineContext),
            produceFile = { tempFolder.newFile("$name.preferences_pb") },
        )

    @Test
    fun addSelectUpdateAndDeleteDevices() = runTest {
        val prefs = TataPreferences(createStore("crud"))

        val initial = prefs.current()
        assertTrue(initial.devices.isEmpty())
        assertNull(initial.selectedDevice)
        assertTrue(initial.canAddDevice)

        val add1 = prefs.addDevice("Golf", "+36301111111", "pw1")
        assertTrue(add1 is DeviceSaveResult.Success)
        val id1 = (add1 as DeviceSaveResult.Success).deviceId

        val add2 = prefs.addDevice("Bike", "+36302222222", "pw2")
        assertTrue(add2 is DeviceSaveResult.Success)
        val id2 = (add2 as DeviceSaveResult.Success).deviceId

        // Adding a device selects the newly added device.
        var state = prefs.current()
        assertEquals(2, state.devices.size)
        assertEquals(id2, state.selectedDeviceId)
        assertEquals("Bike", state.selectedDevice?.name)

        // Switching selection works.
        prefs.selectDevice(id1)
        state = prefs.current()
        assertEquals(id1, state.selectedDeviceId)
        assertEquals("Golf", state.selectedDevice?.name)

        // Updating name/phone/password keeps the same id and allows keeping its own name/phone.
        val upd = prefs.updateDevice(id1, "VW Golf", "+36301111111", "newpw")
        assertEquals(DeviceSaveResult.Success(id1), upd)
        state = prefs.current()
        assertEquals("VW Golf", state.selectedDevice?.name)
        assertEquals("newpw", state.selectedDevice?.smsPassword)

        // Deleting selected device switches selection to the remaining device.
        assertTrue(prefs.deleteDevice(id1))
        state = prefs.current()
        assertEquals(1, state.devices.size)
        assertEquals(id2, state.selectedDeviceId)

        // Deleting last device leaves empty state.
        assertTrue(prefs.deleteDevice(id2))
        state = prefs.current()
        assertTrue(state.devices.isEmpty())
        assertNull(state.selectedDeviceId)
        assertNull(state.selectedDevice)
    }

    @Test
    fun enforcesUniqueNameUniquePhoneAndDeviceLimit() = runTest {
        val prefs = TataPreferences(createStore("validation"))

        assertEquals(
            DeviceSaveResult.EmptyName,
            prefs.addDevice("   ", "+36301000001", "12345"),
        )
        assertEquals(
            DeviceSaveResult.EmptyPhone,
            prefs.addDevice("Car 1", "   ", "12345"),
        )
        assertEquals(
            DeviceSaveResult.InvalidPhone,
            prefs.addDevice("Car 1", "not-a-phone", "12345"),
        )

        val ids = mutableListOf<String>()
        for (i in 1..MAX_DEVICES) {
            val res = prefs.addDevice("Car $i", "+3630100000$i", "12345")
            assertTrue("Expected success for device $i, got $res", res is DeviceSaveResult.Success)
            ids += (res as DeviceSaveResult.Success).deviceId
        }

        // Limit reached
        assertFalse(prefs.current().canAddDevice)
        assertEquals(
            DeviceSaveResult.LimitReached,
            prefs.addDevice("Car 6", "+36301000006", "12345"),
        )

        // Updating to duplicate name (case-insensitive) or duplicate normalized phone fails
        assertEquals(
            DeviceSaveResult.DuplicateName,
            prefs.updateDevice(ids[0], "  car 2 ", "+36301000001", "12345"),
        )
        assertEquals(
            DeviceSaveResult.DuplicatePhone,
            prefs.updateDevice(ids[0], "Car 1", "+36 30 100-0002", "12345"),
        )

        // Deleting frees a slot
        assertTrue(prefs.deleteDevice(ids.last()))
        assertTrue(prefs.current().canAddDevice)

        // Duplicate name check on add (case-insensitive)
        assertEquals(
            DeviceSaveResult.DuplicateName,
            prefs.addDevice("CAR 1", "+36309999999", "12345"),
        )
        // Duplicate phone check on add (ignoring spaces/hyphens)
        assertEquals(
            DeviceSaveResult.DuplicatePhone,
            prefs.addDevice("Van", "+36 30 100-0001", "12345"),
        )
        // Fresh name + phone succeeds
        assertTrue(prefs.addDevice("Van", "+36309999999", "12345") is DeviceSaveResult.Success)
    }

    @Test
    fun isolatesStatusAndConfigPerDevice() = runTest {
        val prefs = TataPreferences(createStore("isolation"))

        val idA = (prefs.addDevice("Car A", "+36301111111", "pwA") as DeviceSaveResult.Success).deviceId
        val idB = (prefs.addDevice("Car B", "+36302222222", "pwB") as DeviceSaveResult.Success).deviceId

        prefs.applyStatusUpdate(
            idA,
            statusUpdate {
                carLocation = carLocation {
                    position = position {
                        latitude = 47.5
                        longitude = 19.0
                    }
                    accuracy = 15f
                    battery = 0.85f
                    timestampMs = 1000L
                }
                parkLocation = parkLocation {
                    position = position {
                        latitude = 47.51
                        longitude = 19.01
                    }
                    accuracy = 50f
                }
                eventType = EventType.EVENT_TYPE_PARKING_DETECTED
                serviceEnabled = false
            },
        )

        prefs.beginConfigRequest(idB, PendingConfigChange(newPassword = "pwB2"))
        prefs.applyDeviceConfig(
            idB,
            deviceConfig {
                phoneNumber = "+36309999999"
                serviceEnabled = true
                locatorPollCount = 12
                checkPeriodSeconds = 600
                callAfterBoot = false
                debugAlerts = true
                batteryAlerts = true
                detectParking = false
                keepNSms = 15
            },
        )
        prefs.applyConfigError(idA, "Bad config")

        val state = prefs.current()
        val devA = state.devices.first { it.id == idA }
        val devB = state.devices.first { it.id == idB }

        assertNotNull(devA.carLocation)
        assertEquals(47.5, devA.carLocation!!.latitude, 1e-6)
        assertFalse(devA.carLocation!!.isCellEstimate)
        assertNotNull(devA.parkLocation)
        assertFalse(devA.serviceEnabled)
        assertEquals("Bad config", devA.lastConfigError)
        assertEquals("pwA", devA.smsPassword)
        assertNull(devA.deviceConfig)

        assertNull(devB.carLocation)
        assertNull(devB.parkLocation)
        assertTrue(devB.serviceEnabled)
        assertNull(devB.lastConfigError)
        assertEquals("pwB2", devB.smsPassword)
        assertEquals("+36309999999", devB.deviceConfig?.phoneNumber)
        assertEquals(12, devB.deviceConfig?.locatorPollCount)
    }

    @Test
    fun boundingBoxForFiveKmRadiusMatchesExpectedSpan() {
        val lat = 47.4979
        val lon = 19.0402
        val box = PhoneLocationProvider.boundingBoxForRadius(lat, lon, INITIAL_PHONE_RADIUS_METERS)

        // ~5 km in latitude is ~0.0449 degrees each direction (~0.0898 total)
        assertEquals(0.0449, box.north - lat, 1e-3)
        assertEquals(0.0449, lat - box.south, 1e-3)
        // At ~47.5°N, cos(47.5°) ≈ 0.6756 so longitude delta is ~0.0665 degrees each direction
        assertEquals(0.0665, box.east - lon, 1e-3)
        assertEquals(0.0665, lon - box.west, 1e-3)
    }

    @Test
    fun sanitizesFormattedContactPhoneNumbers() {
        assertEquals("+36301234567", sanitizePhoneNumber("+36 30 123-4567"))
        assertEquals("+36301234567", sanitizePhoneNumber("\u202A+36\u00A0(30)\u00A0123\u00A04567\u202C"))
        assertEquals("06301234567", sanitizePhoneNumber("06 (30) 123-4567"))
        assertEquals("", sanitizePhoneNumber("  - () "))
    }

    @Test
    fun persistsMapDarkThemePreference() = runTest {
        val prefs = TataPreferences(createStore("theme"))
        assertFalse(com.tomicooler.tata.app.data.TataUiState().isLoaded)
        val initial = prefs.current()
        assertTrue(initial.isLoaded)
        assertNull(initial.mapDarkTheme)

        prefs.setMapDarkTheme(true)
        assertEquals(true, prefs.current().mapDarkTheme)

        prefs.setMapDarkTheme(false)
        assertEquals(false, prefs.current().mapDarkTheme)
    }

    @Test
    fun buildConfigUpdateAlwaysIncludesShownFieldsAndOptionalPassword() {
        val withoutPassword = buildConfigUpdate(
            trimmedPhone = "+36301234567",
            newPassword = "",
            polls = 10,
            checkPeriodSeconds = 900,
            debugAlerts = true,
            batteryAlerts = true,
            callAfterBoot = true,
            detectParking = true,
            keepNSms = 20,
        )
        assertTrue(withoutPassword.hasPhoneNumber())
        assertEquals("+36301234567", withoutPassword.phoneNumber)
        assertFalse(withoutPassword.hasSmsPassword())
        assertTrue(withoutPassword.hasLocatorPollCount())
        assertEquals(10, withoutPassword.locatorPollCount)
        assertTrue(withoutPassword.hasCheckPeriodSeconds())
        assertEquals(900, withoutPassword.checkPeriodSeconds)
        assertTrue(withoutPassword.hasDebugAlerts())
        assertTrue(withoutPassword.hasBatteryAlerts())
        assertTrue(withoutPassword.hasCallAfterBoot())
        assertTrue(withoutPassword.hasDetectParking())
        assertTrue(withoutPassword.hasKeepNSms())
        assertEquals(20, withoutPassword.keepNSms)

        val withPassword = buildConfigUpdate(
            trimmedPhone = "",
            newPassword = "54321",
            polls = 15,
            checkPeriodSeconds = 300,
            debugAlerts = false,
            batteryAlerts = false,
            callAfterBoot = false,
            detectParking = false,
            keepNSms = 5,
        )
        assertTrue(withPassword.hasPhoneNumber())
        assertEquals("", withPassword.phoneNumber)
        assertTrue(withPassword.hasSmsPassword())
        assertEquals("54321", withPassword.smsPassword)
        assertEquals(15, withPassword.locatorPollCount)
        assertEquals(300, withPassword.checkPeriodSeconds)
    }

    @Test
    fun beaconDbJsonSerializationAndParsing() {
        val towers = listOf(
            cellTower {
                mcc = 216
                mnc = 30
                lac = 6699
                cellId = 15437
                signalDbm = -73
            },
            cellTower {
                mcc = 216
                mnc = 30
                lac = 6699
                cellId = 15438
                signalDbm = -81
            },
        )
        val req = BeaconDbClient.buildRequestJson(towers)
        assertEquals(
            """{"cellTowers":[{"radioType":"gsm","mobileCountryCode":216,"mobileNetworkCode":30,"locationAreaCode":6699,"cellId":15437,"signalStrength":-73},{"radioType":"gsm","mobileCountryCode":216,"mobileNetworkCode":30,"locationAreaCode":6699,"cellId":15438,"signalStrength":-81}]}""",
            req,
        )
        assertEquals(
            "216-30-6699-15437@-73,216-30-6699-15438@-81",
            BeaconDbClient.formatCellSummary(towers),
        )

        val parsed = BeaconDbClient.parseResponseJson(
            """{"location":{"lat":47.497912,"lng":19.040235},"accuracy":1250.5}""",
        )
        assertNotNull(parsed)
        assertEquals(47.497912, parsed!!.latitude, 1e-6)
        assertEquals(19.040235, parsed.longitude, 1e-6)
        assertEquals(1250.5f, parsed.accuracyMeters, 1e-2f)
        assertNull(BeaconDbClient.parseResponseJson("""{"error":{"code":404}}"""))
    }

    @Test
    fun persistsCellEstimateFlagAndClearsOnGpsFix() = runTest {
        val prefs = TataPreferences(createStore("cell_est"))
        val id = (prefs.addDevice("Car", "+36301111111", "12345") as DeviceSaveResult.Success).deviceId

        prefs.applyCellLocation(
            deviceId = id,
            location = CellLocationResult(47.5, 19.04, 1100f),
            battery = 0.72f,
            timestampMs = 5000L,
        )
        val afterCell = prefs.current().devices.first().carLocation
        assertNotNull(afterCell)
        assertTrue(afterCell!!.isCellEstimate)
        assertEquals(1100f, afterCell.accuracyMeters, 1e-2f)
        assertEquals(0.72f, afterCell.battery, 1e-3f)

        prefs.applyStatusUpdate(
            id,
            statusUpdate {
                carLocation = carLocation {
                    position = position {
                        latitude = 47.51
                        longitude = 19.05
                    }
                    accuracy = 15f
                    battery = 0.70f
                    timestampMs = 6000L
                }
            },
        )
        val afterGps = prefs.current().devices.first().carLocation
        assertNotNull(afterGps)
        assertFalse(afterGps!!.isCellEstimate)
        assertEquals(15f, afterGps.accuracyMeters, 1e-2f)
    }

    @Test
    fun canToggleParkRequiresGpsFixOrExistingParkZone() {
        assertFalse(canTogglePark(null))

        val base = DeviceState(id = "1", name = "Car", pairPhoneNumber = "+36301111111")
        assertFalse(canTogglePark(base))

        val cellOnly = base.copy(
            carLocation = CarState(47.5, 19.04, 1500f, 0.8f, 1000L, isCellEstimate = true),
        )
        assertFalse(canTogglePark(cellOnly))

        val gpsFix = base.copy(
            carLocation = CarState(47.5, 19.04, 15f, 0.8f, 1000L, isCellEstimate = false),
        )
        assertTrue(canTogglePark(gpsFix))

        val parkedWithCellFallback = cellOnly.copy(
            parkLocation = ParkState(47.5, 19.04, 150f),
        )
        assertTrue(canTogglePark(parkedWithCellFallback))
    }
}

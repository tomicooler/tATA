package com.tomicooler.tata.app

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.Preferences
import com.tomicooler.tata.app.data.DeviceConfigState
import com.tomicooler.tata.app.data.DeviceSaveResult
import com.tomicooler.tata.app.data.INITIAL_PHONE_RADIUS_METERS
import com.tomicooler.tata.app.data.MAX_DEVICES
import com.tomicooler.tata.app.data.PendingConfigChange
import com.tomicooler.tata.app.data.PhoneLocationProvider
import com.tomicooler.tata.app.data.TataPreferences
import com.tomicooler.tata.app.ui.buildConfigUpdate
import com.tomicooler.tata.app.ui.sanitizePhoneNumber
import com.tomicooler.tata.proto.EventType
import com.tomicooler.tata.proto.carLocation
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
                apn = "internet"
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
        prefs.applyConfigError(idA, "Bad APN")

        val state = prefs.current()
        val devA = state.devices.first { it.id == idA }
        val devB = state.devices.first { it.id == idB }

        assertNotNull(devA.carLocation)
        assertEquals(47.5, devA.carLocation!!.latitude, 1e-6)
        assertNotNull(devA.parkLocation)
        assertFalse(devA.serviceEnabled)
        assertEquals("Bad APN", devA.lastConfigError)
        assertEquals("pwA", devA.smsPassword)
        assertNull(devA.deviceConfig)

        assertNull(devB.carLocation)
        assertNull(devB.parkLocation)
        assertTrue(devB.serviceEnabled)
        assertNull(devB.lastConfigError)
        assertEquals("pwB2", devB.smsPassword)
        assertEquals("internet", devB.deviceConfig?.apn)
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
        assertNull(prefs.current().mapDarkTheme)

        prefs.setMapDarkTheme(true)
        assertEquals(true, prefs.current().mapDarkTheme)

        prefs.setMapDarkTheme(false)
        assertEquals(false, prefs.current().mapDarkTheme)
    }

    @Test
    fun buildConfigUpdateSkipsBlankApnWhenConfigNotYetLoaded() {
        val notLoadedBlankApn = buildConfigUpdate(
            existing = null,
            trimmedPhone = "+36301234567",
            newPassword = "",
            trimmedApn = "",
            polls = 10,
            checkPeriodSeconds = 900,
            debugAlerts = true,
            batteryAlerts = true,
            callAfterBoot = true,
            detectParking = true,
            keepNSms = 20,
        )
        assertFalse(notLoadedBlankApn.hasApn())

        val notLoadedExplicitApn = buildConfigUpdate(
            existing = null,
            trimmedPhone = "+36301234567",
            newPassword = "",
            trimmedApn = "internet.telekom",
            polls = 10,
            checkPeriodSeconds = 900,
            debugAlerts = true,
            batteryAlerts = true,
            callAfterBoot = true,
            detectParking = true,
            keepNSms = 20,
        )
        assertTrue(notLoadedExplicitApn.hasApn())
        assertEquals("internet.telekom", notLoadedExplicitApn.apn)

        val loadedClearApn = buildConfigUpdate(
            existing = DeviceConfigState(phoneNumber = "+36301234567", apn = "internet.telekom"),
            trimmedPhone = "+36301234567",
            newPassword = "",
            trimmedApn = "",
            polls = 10,
            checkPeriodSeconds = 900,
            debugAlerts = true,
            batteryAlerts = true,
            callAfterBoot = true,
            detectParking = true,
            keepNSms = 20,
        )
        assertTrue(loadedClearApn.hasApn())
        assertEquals("", loadedClearApn.apn)

        val loadedSameApn = buildConfigUpdate(
            existing = DeviceConfigState(phoneNumber = "+36301234567", apn = "internet.telekom"),
            trimmedPhone = "+36301234567",
            newPassword = "",
            trimmedApn = "internet.telekom",
            polls = 10,
            checkPeriodSeconds = 900,
            debugAlerts = true,
            batteryAlerts = true,
            callAfterBoot = true,
            detectParking = true,
            keepNSms = 20,
        )
        assertFalse(loadedSameApn.hasApn())
    }
}

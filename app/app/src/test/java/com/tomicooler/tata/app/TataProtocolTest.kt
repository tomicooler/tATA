package com.tomicooler.tata.app

import com.tomicooler.tata.proto.EventType
import com.tomicooler.tata.proto.configUpdate
import com.tomicooler.tata.app.protocol.TataProtocol
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TataProtocolTest {

    // Golden vectors emitted by `cargo test protocol::tests -- --nocapture` in pico/pico-lib.
    private val goldenStatusEvent =
        "\$Tata/CAESRgolChIJoBRSI5lhR0ARMfd_xGWhMkAVAEB6Qx2vJWQ_IN3dg8PNMBIZChIJhh-cTx2QR0AR4WnoVVPWMUAVAED6QxgBIAE"
    private val goldenConfigEvent =
        "\$Tata/CAEaJwoMKzM2MzAxMjM0NTY3EgZvbmxpbmUYASAKKIQHMAE4AUABSAFQFA"

    @Test
    fun decodeGoldenStatusEvent() {
        val event = TataProtocol.decodeEvent(goldenStatusEvent)
        assertNotNull(event)
        val status = event!!.status
        assertEquals(46.7624859, status.carLocation.position.latitude, 1e-7)
        assertEquals(18.6304591, status.carLocation.position.longitude, 1e-7)
        assertEquals(250.25f, status.carLocation.accuracy, 1e-3f)
        assertEquals(0.8912f, status.carLocation.battery, 1e-4f)
        assertEquals(1_670_077_542_109L, status.carLocation.timestampMs)
        assertEquals(47.1258945, status.parkLocation.position.latitude, 1e-7)
        assertEquals(17.8372091, status.parkLocation.position.longitude, 1e-7)
        assertEquals(500.5f, status.parkLocation.accuracy, 1e-3f)
        assertEquals(EventType.EVENT_TYPE_PARKING_DETECTED, status.eventType)
        assertTrue(status.serviceEnabled)
    }

    @Test
    fun decodeGoldenConfigEvent() {
        val event = TataProtocol.decodeEvent(goldenConfigEvent)
        assertNotNull(event)
        val cfg = event!!.config
        assertEquals("+36301234567", cfg.phoneNumber)
        assertEquals("online", cfg.apn)
        assertTrue(cfg.serviceEnabled)
        assertEquals(10, cfg.locatorPollCount)
        assertEquals(900, cfg.checkPeriodSeconds)
        assertTrue(cfg.callAfterBoot)
        assertTrue(cfg.debugAlerts)
        assertTrue(cfg.batteryAlerts)
        assertTrue(cfg.detectParking)
        assertEquals(20, cfg.keepNSms)
    }

    @Test
    fun commandRoundtripUsesUrlSafeBase64() {
        val cmd = TataProtocol.setConfigCommand(
            password = "12345",
            update = configUpdate {
                phoneNumber = "+36307654321"
                apn = "internet"
                locatorPollCount = 15
                checkPeriodSeconds = 300
                debugAlerts = false
                keepNSms = 10
            },
        )
        val encoded = TataProtocol.encodeCommand(cmd)
        assertTrue(encoded.startsWith("\$Tata/"))
        val payload = encoded.removePrefix("\$Tata/")
        assertFalse(payload.contains('/'))
        assertFalse(payload.contains('+'))
        assertFalse(payload.contains('='))
        val decoded = TataProtocol.decodeCommand(encoded)
        assertEquals(cmd, decoded)
    }

    @Test
    fun rejectsBadPrefixAndCorruptPayload() {
        assertNull(TataProtocol.decodeEvent("\$tATA/not-proto"))
        assertNull(TataProtocol.decodeEvent("\$Tata/%%%invalid%%%"))
        assertNull(TataProtocol.decodeEvent("\$Tata/"))
    }
}

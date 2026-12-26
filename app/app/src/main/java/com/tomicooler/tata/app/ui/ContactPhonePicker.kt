package com.tomicooler.tata.app.ui

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.provider.ContactsContract
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext

data class PickedContact(
    val phoneNumber: String,
    val displayName: String?,
)

internal fun sanitizePhoneNumber(raw: String): String {
    val trimmed = raw.trim()
    val firstMeaningful = trimmed.firstOrNull { it in '0'..'9' || it == '+' }
    val digits = trimmed.filter { it in '0'..'9' }
    if (digits.isEmpty()) return ""
    return if (firstMeaningful == '+') "+$digits" else digits
}

@Composable
fun rememberContactPhonePicker(
    onPicked: (PickedContact) -> Unit,
): () -> Unit {
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.StartActivityForResult(),
    ) { result ->
        if (result.resultCode != Activity.RESULT_OK) return@rememberLauncherForActivityResult
        val contactUri = result.data?.data ?: return@rememberLauncherForActivityResult

        val projection = arrayOf(
            ContactsContract.CommonDataKinds.Phone.NUMBER,
            ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME,
        )
        try {
            context.contentResolver.query(contactUri, projection, null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val numberIndex = cursor.getColumnIndex(ContactsContract.CommonDataKinds.Phone.NUMBER)
                    val nameIndex = cursor.getColumnIndex(ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME)
                    val rawNumber = if (numberIndex >= 0) cursor.getString(numberIndex).orEmpty() else ""
                    val displayName = if (nameIndex >= 0) cursor.getString(nameIndex)?.trim() else null
                    val sanitized = sanitizePhoneNumber(rawNumber)
                    if (sanitized.isNotEmpty()) {
                        onPicked(
                            PickedContact(
                                phoneNumber = sanitized,
                                displayName = displayName?.ifEmpty { null },
                            ),
                        )
                    }
                }
            }
        } catch (_: Exception) {
            Toast.makeText(context, "Could not read selected contact", Toast.LENGTH_SHORT).show()
        }
    }

    return {
        val intent = Intent(Intent.ACTION_PICK, ContactsContract.CommonDataKinds.Phone.CONTENT_URI)
        try {
            launcher.launch(intent)
        } catch (_: ActivityNotFoundException) {
            Toast.makeText(context, "No contacts app available", Toast.LENGTH_SHORT).show()
        }
    }
}

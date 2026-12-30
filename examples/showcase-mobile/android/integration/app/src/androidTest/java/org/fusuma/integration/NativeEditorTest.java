package org.fusuma.integration;

import static org.junit.Assert.*;

import android.app.Instrumentation;
import android.content.Context;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.view.Display;
import android.view.WindowManager;
import android.view.inputmethod.ExtractedText;
import android.view.inputmethod.ExtractedTextRequest;
import android.view.inputmethod.InputConnection;

import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;

import org.junit.Test;
import org.junit.runner.RunWith;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.concurrent.TimeUnit;
import java.util.function.BooleanSupplier;

@RunWith(AndroidJUnit4.class)
public final class NativeEditorTest {
    private static final String TARGET = "dev.dodaitech.fusuma.showcase";
    private static final String IME = "org.fusuma.integration/.TestIme";
    private final Instrumentation instrumentation = InstrumentationRegistry.getInstrumentation();
    private final Context context = instrumentation.getTargetContext();

    private String shell(String command) throws Exception {
        try (ParcelFileDescriptor pfd = instrumentation.getUiAutomation().executeShellCommand(command);
             InputStream in = new FileInputStream(pfd.getFileDescriptor());
             ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            byte[] buffer = new byte[4096];
            for (int n; (n = in.read(buffer)) != -1;) out.write(buffer, 0, n);
            return new String(out.toByteArray(), StandardCharsets.UTF_8).trim();
        }
    }

    private static void waitFor(String what, BooleanSupplier condition) {
        long end = SystemClock.uptimeMillis() + TimeUnit.SECONDS.toMillis(30);
        while (SystemClock.uptimeMillis() < end) {
            if (condition.getAsBoolean()) return;
            SystemClock.sleep(100);
        }
        fail("timed out waiting for " + what);
    }

    private static String hash(File file) throws Exception {
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        try (InputStream in = new FileInputStream(file)) {
            byte[] buffer = new byte[8192];
            for (int n; (n = in.read(buffer)) != -1;) digest.update(buffer, 0, n);
        }
        StringBuilder out = new StringBuilder();
        for (byte b : digest.digest()) out.append(String.format(java.util.Locale.ROOT, "%02x", b & 255));
        return out.toString();
    }

    private static ExtractedText snapshot(InputConnection connection) {
        return connection.getExtractedText(new ExtractedTextRequest(), 0);
    }

    private static String text(InputConnection connection) {
        if (connection == null) return null;
        ExtractedText snapshot = snapshot(connection);
        return snapshot == null || snapshot.text == null ? null : snapshot.text.toString();
    }

    @Test public void actualImeComposesDeletesCommitsAndRotates() throws Exception {
        assertEquals("managed-device API must be 35", 35, android.os.Build.VERSION.SDK_INT);
        String expectedHash = InstrumentationRegistry.getArguments().getString("apkSha256", "");
        String taps = InstrumentationRegistry.getArguments().getString("taps", "");
        assertTrue("exact APK SHA-256 required", expectedHash.matches("[0-9a-f]{64}"));
        assertTrue("explicit pixel tap plan required (x:y,x:y,...)", taps.matches("[0-9]+:[0-9]+(,[0-9]+:[0-9]+)*"));
        String oldIme = shell("settings get secure default_input_method");
        String oldAuto = shell("settings get system accelerometer_rotation");
        String oldRotation = shell("settings get system user_rotation");
        assertFalse("test only runs on a fresh managed device", shell("pm path " + TARGET).contains("package:"));
        File targetApk = new File(context.getFilesDir(), "fusuma-editor.apk");
        try {
            try (InputStream in = context.getAssets().open("fusuma-editor.apk");
                 FileOutputStream out = new FileOutputStream(targetApk)) {
                byte[] buffer = new byte[8192];
                for (int n; (n = in.read(buffer)) != -1;) out.write(buffer, 0, n);
            }
            assertEquals("Gradle-packaged APK changed", expectedHash, hash(targetApk));
            // Debug harness is run-as-able. Shell, not the harness app, writes its own temp file.
            shell("run-as org.fusuma.integration cat files/fusuma-editor.apk > /data/local/tmp/fusuma-editor.apk");
            assertTrue("device copy mismatch", shell("sha256sum /data/local/tmp/fusuma-editor.apk").startsWith(expectedHash + " "));
            assertTrue("target APK installation failed", shell("pm install -r -t /data/local/tmp/fusuma-editor.apk").contains("Success"));
            assertTrue("test IME did not enable", shell("ime enable " + IME).contains("enabled"));
            assertTrue("test IME did not become default", shell("ime set " + IME).contains("selected"));
            assertTrue("target did not launch", shell("am start -W -n " + TARGET + "/.FusumaInputActivity").contains("Status: ok"));
            SystemClock.sleep(2000); // NativeActivity starts its event loop asynchronously.
            for (String tap : taps.split(",")) {
                String[] xy = tap.split(":");
                shell("input tap " + xy[0] + " " + xy[1]);
                SystemClock.sleep(500);
            }
            waitFor("actual Fusuma InputConnection", () -> TestIme.targetConnection(TARGET) != null);
            InputConnection connection = TestIme.targetConnection(TARGET);
            waitFor("document snapshot", () -> text(connection) != null);
            String initial = text(connection);
            assertTrue("select end", connection.setSelection(initial.length(), initial.length()));
            assertTrue("compose", connection.setComposingText("ab", 1));
            waitFor("composed text", () -> (initial + "ab").equals(text(connection)));
            assertTrue("delete composed character", connection.deleteSurroundingText(1, 0));
            waitFor("composed deletion", () -> (initial + "a").equals(text(connection)));
            assertTrue("commit", connection.commitText("Z", 1));
            waitFor("committed text", () -> (initial + "Z").equals(text(connection)));
            shell("settings put system accelerometer_rotation 0");
            shell("settings put system user_rotation 1");
            WindowManager wm = (WindowManager) context.getSystemService(Context.WINDOW_SERVICE);
            waitFor("landscape rotation", () -> wm.getDefaultDisplay().getRotation() == android.view.Surface.ROTATION_90);
            waitFor("editor connection after rotation", () -> TestIme.targetConnection(TARGET) != null);
            waitFor("committed text after rotation", () -> (initial + "Z").equals(text(TestIme.targetConnection(TARGET))));
        } finally {
            shell("am force-stop " + TARGET);
            shell("pm uninstall " + TARGET);
            shell("rm -f /data/local/tmp/fusuma-editor.apk");
            if (oldIme.matches("[A-Za-z0-9_.$/]+")) shell("ime set " + oldIme);
            if (oldAuto.matches("[01]")) shell("settings put system accelerometer_rotation " + oldAuto);
            if (oldRotation.matches("[0-3]")) shell("settings put system user_rotation " + oldRotation);
            targetApk.delete();
        }
    }
}

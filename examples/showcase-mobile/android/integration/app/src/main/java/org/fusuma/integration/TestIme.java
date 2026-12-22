package org.fusuma.integration;

import android.inputmethodservice.InputMethodService;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;

/** Test-only IME in the instrumentation target process, not in the showcase APK. */
public final class TestIme extends InputMethodService {
    private static volatile TestIme instance;
    private volatile String editorPackage;

    @Override public void onCreate() { super.onCreate(); instance = this; }
    @Override public void onDestroy() { instance = null; super.onDestroy(); }
    @Override public void onStartInput(EditorInfo info, boolean restarting) {
        super.onStartInput(info, restarting);
        editorPackage = info == null ? null : info.packageName;
    }
    @Override public void onFinishInput() { editorPackage = null; super.onFinishInput(); }
    @Override public View onCreateInputView() {
        View view = new View(this);
        view.setMinimumHeight((int) (240 * getResources().getDisplayMetrics().density));
        return view;
    }
    public static InputConnection targetConnection(String expectedPackage) {
        TestIme ime = instance;
        return ime != null && expectedPackage.equals(ime.editorPackage)
                ? ime.getCurrentInputConnection() : null;
    }
}

package dev.dodaitech.fusuma.showcase;

import android.app.NativeActivity;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.widget.FrameLayout;

/**
 * Opt-in NativeActivity input owner. The native window remains NativeActivity's surface.
 * It is inert until the native host explicitly requests focus after disabling the winit IME.
 */
public final class FusumaInputActivity extends NativeActivity {
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final EditorFocusGate focusGate = new EditorFocusGate();
    private volatile long uiEpoch;
    private FusumaInputView inputView;
    private long inputSession;

    @Override protected void onCreate(Bundle state) { super.onCreate(state); }

    @Override protected void onResume() {
        // NativeActivity can resume its app thread inside super.onResume().
        focusGate.resume();
        uiEpoch = focusGate.epoch();
        super.onResume();
    }

    @Override protected void onPause() {
        focusGate.pause();
        uiEpoch = focusGate.epoch();
        removeInputView();
        super.onPause();
    }

    @Override protected void onDestroy() {
        focusGate.pause();
        uiEpoch = focusGate.epoch();
        removeInputView();
        super.onDestroy();
    }

    /**
     * Called by the native host on focus transitions, never by polling. The handle is
     * the per-resume native host generation; sessions are nonzero and never reused.
     * Serial numbers strictly increase for this Activity, including blur events.
     * The host must suppress winit IME and define raw hardware-key ownership first.
     */
    public void requestEditorFocus(long handle, long session, long serial, boolean focused) {
        final long postedEpoch = uiEpoch;
        ui.post(() -> {
            long current = NativeEditorTransport.nativeHandle();
            if (!focusGate.accept(postedEpoch, handle, current, serial, session, focused)) return;
            if (!focused) {
                // A late blur must not close a newer focus session.
                if (session == inputSession) removeInputView();
                return;
            }
            // Duplicate focus notifications must not close and reuse the live session.
            if (session == inputSession) return;
            removeInputView();
            if (!NativeEditorTransport.nativeOpen(handle, session)) return;
            try {
                inputView = new FusumaInputView(this, new NativeEditorTransport(handle));
                inputSession = session;
                // addContentView preserves NativeActivity's native surface and content view.
                // No listener/background/click handler is installed on this 1px IME anchor.
                FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(1, 1, Gravity.TOP | Gravity.START);
                addContentView(inputView, params);
                if (!inputView.activate(session)) removeInputView();
            } catch (RuntimeException | Error failure) {
                // nativeOpen succeeded: release its admission even if construction,
                // attachment, or focus setup fails before the view owns the session.
                NativeEditorTransport.nativeClose(handle, session);
                removeInputView();
                throw failure;
            }
        });
    }

    private void removeInputView() {
        if (inputView == null) return;
        inputView.shutdown();
        android.view.ViewParent parent = inputView.getParent();
        if (parent instanceof android.view.ViewGroup) {
            ((android.view.ViewGroup) parent).removeView(inputView);
        }
        inputView = null;
        inputSession = 0;
    }
}

package dev.dodaitech.fusuma.showcase;

import android.content.Context;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Looper;
import android.text.TextUtils;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.ExtractedText;
import android.view.inputmethod.ExtractedTextRequest;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

/**
 * Opt-in keyboard-owning view installed by FusumaInputActivity only after an
 * explicit native focus notification. The host must coordinate winit's competing
 * keyboard ownership before requesting activation.
 */
public final class FusumaInputView extends View {
    public static final int SELECT = 1;
    public static final int COMPOSE = 2;
    public static final int COMMIT = 3;
    public static final int FINISH = 4;
    public static final int DELETE_SURROUNDING = 5;
    public static final int DELETE_SURROUNDING_CODEPOINTS = 6;

    /** Immutable virtual document in UTF-16 units. Revision changes on every mutation. */
    public static final class Snapshot {
        public final long revision;
        public final String text;
        public final int selectionStart, selectionEnd, composingStart, composingEnd;

        public Snapshot(long revision, String text, int selectionStart, int selectionEnd,
                        int composingStart, int composingEnd) {
            this.revision = revision;
            this.text = text;
            this.selectionStart = selectionStart;
            this.selectionEnd = selectionEnd;
            this.composingStart = composingStart;
            this.composingEnd = composingEnd;
        }

        private boolean boundary(int index) {
            return index >= 0 && index <= text.length()
                    && !(index > 0 && index < text.length()
                    && Character.isHighSurrogate(text.charAt(index - 1))
                    && Character.isLowSurrogate(text.charAt(index)));
        }

        boolean valid() {
            if (text == null || !boundary(selectionStart) || !boundary(selectionEnd)) return false;
            if (composingStart == -1 && composingEnd == -1) return true;
            return boundary(composingStart) && boundary(composingEnd) && composingStart < composingEnd;
        }
    }

    public static final class EditResult {
        public final boolean accepted;
        public final Snapshot snapshot;
        public EditResult(boolean accepted, Snapshot snapshot) {
            this.accepted = accepted;
            this.snapshot = snapshot;
        }
    }

    /**
     * App-thread transport, implemented by the host/JNI layer. Called only on
     * the input worker. An accepted edit means the app has actually applied it.
     * A null result is allowed only if cancellation happened before execution,
     * or the host definitively closed before the request began. Once execution
     * starts the implementation MUST resolve its real result, even after close.
     * Methods must not hold Java UI locks while waiting for the app thread.
     */
    public interface Transport {
        Snapshot snapshot(long session);
        EditResult edit(long session, long revision, int operation, String text, int a, int b);
        /** Nonblocking: invalidate future work; retain resources for in-flight work. */
        void close(long session);
    }

    private final Transport transport;
    private final HandlerThread inputThread;
    private final Handler worker;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private volatile long activeSession;
    private volatile boolean closed;

    public FusumaInputView(Context context, Transport transport) {
        super(context);
        if (transport == null) throw new IllegalArgumentException("transport required");
        this.transport = transport;
        setFocusable(true);
        setFocusableInTouchMode(true);
        inputThread = new HandlerThread("fusuma-ime");
        inputThread.start();
        worker = new Handler(inputThread.getLooper());
    }

    /** UI thread only. Session must be a nonzero, never-reused focus token. */
    public boolean activate(long session) {
        requireUi();
        if (closed || session == 0 || activeSession != 0) throw new IllegalStateException("session unavailable");
        activeSession = session;
        if (!requestFocus()) {
            activeSession = 0;
            transport.close(session);
            return false;
        }
        InputMethodManager imm = (InputMethodManager) getContext().getSystemService(Context.INPUT_METHOD_SERVICE);
        imm.restartInput(this);
        imm.showSoftInput(this, 0);
        return true;
    }

    /** UI thread only. Invalidate this session before the focused editor changes. */
    public void deactivate() {
        requireUi();
        long session = activeSession;
        activeSession = 0;
        if (session != 0) transport.close(session);
        InputMethodManager imm = (InputMethodManager) getContext().getSystemService(Context.INPUT_METHOD_SERVICE);
        imm.hideSoftInputFromWindow(getWindowToken(), 0);
        clearFocus();
    }

    /** UI thread only, exactly once. Does not wait for an in-flight operation. */
    public void shutdown() {
        requireUi();
        if (closed) return;
        closed = true;
        deactivate();
        inputThread.quitSafely();
    }

    private static void requireUi() {
        if (Looper.myLooper() != Looper.getMainLooper()) throw new IllegalStateException("UI thread required");
    }

    @Override public boolean onCheckIsTextEditor() { return !closed && activeSession != 0; }

    @Override public InputConnection onCreateInputConnection(EditorInfo info) {
        long session = activeSession;
        if (closed || session == 0) return null;
        info.inputType = android.text.InputType.TYPE_CLASS_TEXT;
        info.imeOptions = EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
        // Initial state is unknown here: do not synchronously ask the app from UI.
        info.initialSelStart = -1;
        info.initialSelEnd = -1;
        return new Connection(session);
    }

    private final class Connection extends BaseInputConnection {
        private final long session;
        private volatile boolean connectionClosed;
        Connection(long session) { super(FusumaInputView.this, false); this.session = session; }
        @Override public Handler getHandler() { return worker; }

        private boolean live() {
            return Looper.myLooper() == worker.getLooper() && !connectionClosed
                    && !closed && session == activeSession;
        }

        private Snapshot current() {
            if (!live()) return null;
            Snapshot s = transport.snapshot(session);
            return live() && s != null && s.valid() ? s : null;
        }

        private void refresh(Snapshot state) {
            ui.post(() -> {
                if (closed || activeSession != session) return;
                InputMethodManager imm = (InputMethodManager) getContext().getSystemService(Context.INPUT_METHOD_SERVICE);
                if (state == null || !state.valid()) {
                    imm.restartInput(FusumaInputView.this);
                } else {
                    imm.updateSelection(FusumaInputView.this, state.selectionStart, state.selectionEnd,
                            state.composingStart, state.composingEnd);
                }
            });
        }

        private boolean edit(int operation, String text, int a, int b) {
            Snapshot before = current();
            if (before == null) { refresh(null); return false; }
            EditResult result = transport.edit(session, before.revision, operation, text, a, b);
            // Even if focus was lost while an already-running edit completed,
            // its actual outcome must be returned, never reported as cancelled.
            if (result == null) { refresh(null); return false; }
            refresh(result.snapshot);
            return result.accepted;
        }

        @Override public boolean setSelection(int start, int end) { return edit(SELECT, "", start, end); }
        @Override public boolean setComposingText(CharSequence text, int cursor) {
            return text != null && edit(COMPOSE, text.toString(), cursor, 0);
        }
        @Override public boolean commitText(CharSequence text, int cursor) {
            return text != null && edit(COMMIT, text.toString(), cursor, 0);
        }
        @Override public boolean finishComposingText() { return edit(FINISH, "", 0, 0); }

        @Override public CharSequence getTextBeforeCursor(int length, int flags) {
            Snapshot s = current();
            if (s == null || length < 0) return null;
            int cursor = Math.min(s.selectionStart, s.selectionEnd);
            int start = Math.max(0, cursor - length);
            if (!s.boundary(start)) start++;
            return s.text.substring(start, cursor);
        }
        @Override public CharSequence getTextAfterCursor(int length, int flags) {
            Snapshot s = current();
            if (s == null || length < 0) return null;
            int cursor = Math.max(s.selectionStart, s.selectionEnd);
            int end = cursor + Math.min(length, s.text.length() - cursor);
            if (!s.boundary(end)) end--;
            return s.text.substring(cursor, end);
        }
        @Override public CharSequence getSelectedText(int flags) {
            Snapshot s = current();
            return s == null ? null : s.text.substring(Math.min(s.selectionStart, s.selectionEnd),
                    Math.max(s.selectionStart, s.selectionEnd));
        }
        @Override public int getCursorCapsMode(int reqModes) {
            Snapshot s = current();
            return s == null ? 0 : TextUtils.getCapsMode(s.text, Math.min(s.selectionStart, s.selectionEnd), reqModes);
        }
        @Override public ExtractedText getExtractedText(ExtractedTextRequest request, int flags) {
            Snapshot s = current();
            if (s == null) return null;
            ExtractedText result = new ExtractedText();
            result.text = s.text;
            result.selectionStart = s.selectionStart;
            result.selectionEnd = s.selectionEnd;
            result.startOffset = 0;
            result.partialStartOffset = -1;
            result.partialEndOffset = -1;
            return result;
        }
        // No local editable, partial batch, or hardware-key forwarding:
        // refusing is safer than duplicate or unacknowledged edits.
        @Override public boolean beginBatchEdit() { return false; }
        @Override public boolean endBatchEdit() { return false; }
        @Override public boolean deleteSurroundingText(int before, int after) {
            return before >= 0 && after >= 0 && edit(DELETE_SURROUNDING, "", before, after);
        }
        @Override public boolean deleteSurroundingTextInCodePoints(int before, int after) {
            return before >= 0 && after >= 0 && edit(DELETE_SURROUNDING_CODEPOINTS, "", before, after);
        }
        @Override public boolean sendKeyEvent(KeyEvent event) { return false; }
        @Override public void closeConnection() { connectionClosed = true; }
    }
}

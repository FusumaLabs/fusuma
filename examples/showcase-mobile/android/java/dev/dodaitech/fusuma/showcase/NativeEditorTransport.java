package dev.dodaitech.fusuma.showcase;

/** JNI methods are served by the active native host; all edit results are acknowledgements. */
public final class NativeEditorTransport implements FusumaInputView.Transport {
    private final long handle;

    public NativeEditorTransport(long handle) {
        if (handle == 0) throw new IllegalArgumentException("native handle required");
        this.handle = handle;
    }

    /** Zero means there is no active native editor host. Changes on every resume. */
    public static native long nativeHandle();
    static native boolean nativeOpen(long handle, long session);
    private static native FusumaInputView.Snapshot nativeSnapshot(long handle, long session);
    private static native FusumaInputView.EditResult nativeEdit(
            long handle, long session, long revision, int operation, String text, int a, int b);
    private static native void nativeClose(long handle, long session);

    @Override public FusumaInputView.Snapshot snapshot(long session) {
        return nativeSnapshot(handle, session);
    }

    @Override public FusumaInputView.EditResult edit(long session, long revision,
                                                     int operation, String text, int a, int b) {
        return nativeEdit(handle, session, revision, operation, text, a, b);
    }

    @Override public void close(long session) {
        // The native endpoint must invalidate queued work without waiting for the app thread.
        nativeClose(handle, session);
    }
}

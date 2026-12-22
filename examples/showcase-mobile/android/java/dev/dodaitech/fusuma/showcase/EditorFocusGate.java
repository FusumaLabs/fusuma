package dev.dodaitech.fusuma.showcase;

/** UI-thread-only sequencing; the host supplies a fresh handle on each resume. */
final class EditorFocusGate {
    private boolean resumed;
    private long epoch;
    private long serial;

    void resume() { epoch++; resumed = true; }
    void pause() { resumed = false; epoch++; }
    long epoch() { return epoch; }

    boolean accept(long postedEpoch, long requestHandle, long currentHandle,
                   long requestSerial, long session, boolean focused) {
        if (!resumed || postedEpoch != epoch || requestHandle == 0
                || requestHandle != currentHandle || requestSerial <= serial
                || (focused && session == 0)) return false;
        serial = requestSerial;
        return true;
    }
}

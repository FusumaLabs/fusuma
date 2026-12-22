package dev.dodaitech.fusuma.showcase;

/** Pure sequencing fixture; it does not exercise Android focus or an IME. */
public final class EditorFocusGateTest {
    private static void require(boolean value) {
        if (!value) throw new AssertionError("focus gate");
    }
    public static void main(String[] args) {
        EditorFocusGate gate = new EditorFocusGate();
        require(!gate.accept(0, 1, 1, 1, 1, true));
        gate.resume();
        long first = gate.epoch();
        require(!gate.accept(first, 0, 0, 1, 1, true));
        require(!gate.accept(first, 1, 2, 1, 1, true));
        require(!gate.accept(first, 1, 1, 1, 0, true));
        require(gate.accept(first, 1, 1, 1, 7, true));
        require(!gate.accept(first, 1, 1, 1, 7, false));
        require(gate.accept(first, 1, 1, 2, 7, false));
        gate.pause();
        require(!gate.accept(first, 1, 1, 3, 8, true));
        gate.resume();
        require(!gate.accept(first, 1, 1, 3, 8, true));
        require(!gate.accept(gate.epoch(), 1, 2, 3, 8, true));
        require(gate.accept(gate.epoch(), 2, 2, 3, 8, true));
    }
}

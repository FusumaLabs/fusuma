package dev.dodaitech.fusuma.showcase;

/** Pure snapshot invariants; does not instantiate Android views or exercise an IME. */
public final class FusumaInputViewTest {
    private static void require(boolean value) {
        if (!value) throw new AssertionError("snapshot validation");
    }

    public static void main(String[] args) {
        String text = "a\ud83d\ude00b";
        require(new FusumaInputView.Snapshot(1, text, 1, 3, 1, 3).valid());
        require(!new FusumaInputView.Snapshot(1, text, 2, 3, -1, -1).valid());
        require(!new FusumaInputView.Snapshot(1, text, 1, 3, 1, 2).valid());
        require(!new FusumaInputView.Snapshot(1, text, 1, 3, 3, 1).valid());
        require(!new FusumaInputView.Snapshot(1, text, -1, 3, -1, -1).valid());
        require(!new FusumaInputView.Snapshot(1, null, 0, 0, -1, -1).valid());
        require(new FusumaInputView.Snapshot(1, "", 0, 0, -1, -1).valid());
    }
}

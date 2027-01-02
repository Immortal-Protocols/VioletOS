package android.text;

/** Text that can be edited; there are no spans here. */
public class SpannableStringBuilder implements Editable {
    private final StringBuilder text;
    /** Not Android's: a field hears of every change. */
    public Runnable changed;

    public SpannableStringBuilder() { this(""); }
    public SpannableStringBuilder(CharSequence s) { text = new StringBuilder(s); }

    @Override public Editable replace(int start, int end, CharSequence with) {
        text.replace(start, end, with.toString());
        if (changed != null) changed.run();
        return this;
    }
    @Override public Editable insert(int at, CharSequence s) { return replace(at, at, s); }
    @Override public Editable delete(int start, int end) { return replace(start, end, ""); }
    @Override public void clear() { replace(0, length(), ""); }
    @Override public Editable append(CharSequence s) { return insert(length(), s); }
    @Override public Editable append(CharSequence s, int start, int end) { return append(s.subSequence(start, end)); }
    @Override public Editable append(char c) { return append(String.valueOf(c)); }
    @Override public int length() { return text.length(); }
    @Override public char charAt(int i) { return text.charAt(i); }
    @Override public CharSequence subSequence(int start, int end) { return text.substring(start, end); }
    @Override public String toString() { return text.toString(); }
}

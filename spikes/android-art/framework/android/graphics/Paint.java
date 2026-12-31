package android.graphics;

import violet.Glass;

public class Paint {
    public static final int ANTI_ALIAS_FLAG = 1;
    public enum Align { LEFT, CENTER, RIGHT }

    private int color = Color.BLACK;
    private float textSize = 12, strokeWidth;
    private Align align = Align.LEFT;
    private Typeface face = Typeface.DEFAULT;

    public Paint() {}
    public Paint(int flags) {} // everything here is antialiased

    public void setColor(int c) { color = c; }
    public int getColor() { return color; }
    public void setAlpha(int a) { color = a << 24 | color & 0xffffff; }
    public void setTextSize(float px) { textSize = px; }
    public float getTextSize() { return textSize; }
    public void setTextAlign(Align a) { align = a; }
    public Align getTextAlign() { return align; }
    public void setStrokeWidth(float w) { strokeWidth = w; }
    public float getStrokeWidth() { return strokeWidth; }
    public Typeface setTypeface(Typeface f) { return face = f == null ? Typeface.DEFAULT : f; }
    public Typeface getTypeface() { return face; }
    public float measureText(String s) { return Glass.textWidth(s, textSize, face()); }
    /** Above the baseline, so negative. */
    public float ascent() { return -(Glass.textHeight(textSize, face()) >> 16); }
    public float descent() { return (short) Glass.textHeight(textSize, face()); }

    int face() { return face == Typeface.DEFAULT_BOLD ? 1 : face == Typeface.MONOSPACE ? 2 : 0; }
}

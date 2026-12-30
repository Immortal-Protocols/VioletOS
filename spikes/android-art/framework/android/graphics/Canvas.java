package android.graphics;

import java.util.ArrayDeque;
import violet.Glass;

/** Draws straight on the window; filled shapes, lines and text, moved by translate. */
public class Canvas {
    private float dx, dy;
    private final ArrayDeque<float[]> saved = new ArrayDeque<>();

    public int save() { saved.push(new float[] {dx, dy}); return saved.size(); }
    public void restore() { float[] s = saved.pop(); dx = s[0]; dy = s[1]; }
    public void translate(float x, float y) { dx += x; dy += y; }

    public void drawColor(int c) { Glass.roundRect(0, 0, 32767, 32767, 0, c); }
    public void drawRect(float l, float t, float r, float b, Paint p) { drawRoundRect(l, t, r, b, 0, 0, p); }
    public void drawRoundRect(float l, float t, float r, float b, float rx, float ry, Paint p) {
        Glass.roundRect(l + dx, t + dy, r + dx, b + dy, rx, p.getColor());
    }
    public void drawCircle(float x, float y, float radius, Paint p) { Glass.circle(x + dx, y + dy, radius, p.getColor()); }
    public void drawLine(float x0, float y0, float x1, float y1, Paint p) {
        Glass.line(x0 + dx, y0 + dy, x1 + dx, y1 + dy, Math.max(1, p.getStrokeWidth()), p.getColor());
    }
    public void drawText(String s, float x, float y, Paint p) {
        if (p.getTextAlign() != Paint.Align.LEFT) x -= p.measureText(s) / (p.getTextAlign() == Paint.Align.CENTER ? 2 : 1);
        Glass.text(s, x + dx, y + dy, p.getTextSize(), p.bold(), p.getColor());
    }
}

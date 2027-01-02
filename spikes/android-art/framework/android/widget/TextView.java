package android.widget;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.util.AttributeSet;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import java.util.ArrayList;
import violet.Apk;
import violet.Axml;

/** Text of one style, in as many lines as its width asks for. */
public class TextView extends View {
    public interface OnEditorActionListener { boolean onEditorAction(TextView v, int action, KeyEvent e); }

    private static final int CENTER_ACROSS = 7;

    protected final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private CharSequence text;
    private int gravity;
    private boolean single;
    private String[] lines;  // of `text` in `room` pixels
    private int room = -1;

    public TextView(Context c) { this(c, null); }
    public TextView(Context c, AttributeSet given) {
        super(c, given);
        text = keep("");
        paint.setTextSize(14 * Apk.DENSITY);
        if (given == null) return;
        paint.setColor(0xff212121); // Material's black at 87 %, on its light ground
        Axml x = (Axml) given;
        paint.setTextSize(x.length(0x01010095, paint.getTextSize()));
        paint.setColor(x.integer(0x01010098, paint.getColor()) | 0xff000000);
        int face = x.integer(0x01010096, 0), style = x.integer(0x01010097, 0);
        if (face == 2) Apk.missing("a serif typeface");
        paint.setTypeface(face == 3 ? Typeface.MONOSPACE : (style & 1) != 0 ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        gravity = x.integer(0x010100af, 0);
        single = x.bool(0x0101015d, false);
        String s = x.string(0x0101014f);
        if (s != null) setText(s);
    }

    /** What an editable field keeps instead of the text it is given. */
    CharSequence keep(CharSequence s) { return s; }
    public CharSequence getText() { return text; }
    public final void setText(CharSequence s) { text = keep(s == null ? "" : s); textChanged(); }
    public final void setText(int id) { setText(getContext().getString(id)); }
    void textChanged() {
        lines = null;
        if (getLayoutParams() == null || getLayoutParams().width == -2 || getLayoutParams().height == -2) requestLayout();
        invalidate();
    }
    private void style() { lines = null; requestLayout(); invalidate(); }
    /** unit 0 (TypedValue.COMPLEX_UNIT_PX): pixels; 1 and 2, dp and sp. */
    public void setTextSize(int unit, float n) {
        if (unit > 2) throw new UnsupportedOperationException("text size unit " + unit);
        paint.setTextSize(unit == 0 ? n : n * Apk.DENSITY);
        style();
    }
    public void setTextSize(float sp) { setTextSize(2, sp); }
    public void setTextColor(int c) { paint.setColor(c); invalidate(); }
    public void setTypeface(Typeface f) { paint.setTypeface(f); style(); }
    public void setGravity(int g) { gravity = g; invalidate(); }
    public void setSingleLine(boolean s) { single = s; style(); }
    boolean single() { return single; }

    private String[] lines(int width) {
        if (lines != null && width == room) return lines;
        room = width;
        ArrayList<String> out = new ArrayList<>();
        if (single) out.add(text.toString().replace('\n', ' '));
        else for (String part : text.toString().split("\n", -1)) {
            while (paint.measureText(part) > width) {
                int fits = 0, over = part.length(); // the most letters that fit
                while (over - fits > 1) {
                    int half = (fits + over) / 2;
                    if (paint.measureText(part.substring(0, half)) <= width) fits = half; else over = half;
                }
                int space = part.lastIndexOf(' ', fits), end = space > 0 ? space : Math.max(1, fits);
                out.add(part.substring(0, end));
                part = part.substring(space > 0 ? end + 1 : end);
            }
            out.add(part);
        }
        return lines = out.toArray(new String[0]);
    }
    float lineHeight() { return paint.descent() - paint.ascent(); }

    @Override protected void onMeasure(int w, int h) {
        int pad = mPaddingLeft + mPaddingRight;
        String[] l = lines(MeasureSpec.getMode(w) == MeasureSpec.UNSPECIFIED ? Integer.MAX_VALUE : Math.max(1, MeasureSpec.getSize(w) - pad));
        float widest = 0;
        if (MeasureSpec.getMode(w) != MeasureSpec.EXACTLY) for (String s : l) widest = Math.max(widest, paint.measureText(s));
        setMeasuredDimension(resolveSize((int) Math.ceil(widest) + pad, w),
            resolveSize((int) Math.ceil(lineHeight() * l.length) + mPaddingTop + mPaddingBottom, h));
    }
    @Override protected void onDraw(Canvas c) {
        String[] l = lines(Math.max(1, getWidth() - mPaddingLeft - mPaddingRight));
        float line = lineHeight(), y = mPaddingTop;
        if ((gravity & 0x70) == 0x10) y += (getHeight() - mPaddingTop - mPaddingBottom - line * l.length) / 2;
        for (String s : l) {
            float x = mPaddingLeft, left = getWidth() - mPaddingLeft - mPaddingRight - ((gravity & CENTER_ACROSS) == 0 ? 0 : paint.measureText(s));
            if ((gravity & CENTER_ACROSS) == (Gravity.CENTER & CENTER_ACROSS)) x += left / 2;
            else if ((gravity & CENTER_ACROSS) == 5) x += left;
            c.drawText(s, x, y - paint.ascent(), paint);
            y += line;
        }
    }
}

package android.widget;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.view.Gravity;
import android.view.View;

/** One line of text. */
public class TextView extends View {
    protected final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private CharSequence text = "";
    private int gravity;

    public TextView(Context c) { super(c); paint.setTextSize(28); }

    public CharSequence getText() { return text; }
    public final void setText(CharSequence s) {
        text = s == null ? "" : s;
        if (getLayoutParams() != null && (getLayoutParams().width == -2 || getLayoutParams().height == -2)) requestLayout();
        invalidate();
    }
    /** unit 0 (TypedValue.COMPLEX_UNIT_PX): pixels, the only one here. */
    public void setTextSize(int unit, float px) {
        if (unit != 0) throw new UnsupportedOperationException("text size unit " + unit);
        paint.setTextSize(px);
        requestLayout();
    }
    public void setTextColor(int c) { paint.setColor(c); invalidate(); }
    public void setTypeface(Typeface f) { paint.setTypeface(f); requestLayout(); }
    public void setGravity(int g) { gravity = g; invalidate(); }

    @Override protected void onMeasure(int w, int h) {
        setMeasuredDimension(resolveSize((int) Math.ceil(paint.measureText(text.toString())) + mPaddingLeft + mPaddingRight, w),
            resolveSize((int) Math.ceil(paint.descent() - paint.ascent()) + mPaddingTop + mPaddingBottom, h));
    }
    @Override protected void onDraw(Canvas c) {
        String s = text.toString();
        float x = mPaddingLeft, line = paint.descent() - paint.ascent(), y = mPaddingTop;
        if (gravity == Gravity.CENTER) {
            x += (getWidth() - mPaddingLeft - mPaddingRight - paint.measureText(s)) / 2;
            y += (getHeight() - mPaddingTop - mPaddingBottom - line) / 2;
        }
        c.drawText(s, x, y - paint.ascent(), paint);
    }
}

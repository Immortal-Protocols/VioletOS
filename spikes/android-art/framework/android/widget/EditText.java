package android.widget;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.text.Editable;
import android.text.SpannableStringBuilder;
import android.util.AttributeSet;
import android.view.MotionEvent;
import android.view.inputmethod.EditorInfo;
import violet.Apk;
import violet.Axml;
import violet.Host;

/** One line to write in, with the phone's own keyboard. */
public class EditText extends TextView {
    private static final float DP = Apk.DENSITY;
    private int caret, ime;
    private float scrolled;
    private String hint;
    private OnEditorActionListener action;

    public EditText(Context c) { this(c, null); }
    public EditText(Context c, AttributeSet given) {
        super(c, given);
        Axml x = (Axml) given;
        if (x == null || !x.has(0x01010095)) setTextSize(18);
        if (x != null) hint = x.string(0x01010150);
        if (x == null || !x.has(0x010100d5)) setPadding((int) (4 * DP), (int) (10 * DP), (int) (4 * DP), (int) (15 * DP)); // Material's
    }

    @Override CharSequence keep(CharSequence s) {
        SpannableStringBuilder t = new SpannableStringBuilder(s);
        t.changed = () -> { caret = Math.min(caret, t.length()); textChanged(); };
        caret = 0;
        return t;
    }
    @Override public Editable getText() { return (Editable) super.getText(); }
    public int getSelectionStart() { return caret; }
    public int getSelectionEnd() { return caret; }
    public void setSelection(int at) { caret = Math.max(0, Math.min(at, getText().length())); invalidate(); }
    public void setImeOptions(int options) { ime = options; }
    public int getImeOptions() { return ime; }
    public void setOnEditorActionListener(OnEditorActionListener l) { action = l; }
    @Override public boolean requestFocus() { Host.focus(this); return true; }
    public boolean isFocused() { return Host.focused() == this; }

    /** What the keyboard's last key says. */
    public String actionName() {
        return new String[] {"done", "return", "go", "search", "send", "next", "done", "back"}[Math.min(7, ime & EditorInfo.IME_MASK_ACTION)];
    }
    /** The keyboard's last key was touched: false when the app leaves it to us. */
    public boolean act() {
        int what = ime & EditorInfo.IME_MASK_ACTION;
        return action != null && action.onEditorAction(this, what == 0 ? EditorInfo.IME_ACTION_DONE : what, null);
    }
    public void typed(String s, int at) {
        if (!s.contentEquals(getText())) getText().replace(0, getText().length(), s);
        setSelection(at);
    }

    @Override public boolean onTouchEvent(MotionEvent e) {
        if (e.getAction() != MotionEvent.ACTION_UP) return true;
        String s = getText().toString();
        float x = e.getX() - mPaddingLeft + scrolled;
        int at = 0;
        while (at < s.length() && (paint.measureText(s.substring(0, at)) + paint.measureText(s.substring(0, at + 1))) / 2 < x) at++;
        setSelection(at);
        requestFocus();
        Host.keyboard(true);
        return true;
    }
    @Override protected void onDraw(Canvas c) {
        String s = getText().toString();
        boolean focused = isFocused();
        float room = getWidth() - mPaddingLeft - mPaddingRight, at = paint.measureText(s.substring(0, caret));
        scrolled = Math.max(0, Math.min(Math.max(scrolled, at - room + 2 * DP), at));
        Paint p = new Paint();
        p.setColor(focused ? 0xff009688 : 0xff757575);
        float under = getHeight() - 9 * DP;
        c.drawRect(mPaddingLeft, under, getWidth() - mPaddingRight, under + (focused ? 2 : 1) * DP, p);
        c.save();
        c.clipRect(mPaddingLeft, 0, getWidth() - mPaddingRight + 2 * DP, getHeight());
        c.translate(-scrolled, 0);
        if (s.isEmpty() && hint != null) {
            int ink = paint.getColor();
            paint.setColor(0xff9e9e9e);
            c.drawText(hint, mPaddingLeft, mPaddingTop - paint.ascent(), paint);
            paint.setColor(ink);
        }
        c.drawText(s, mPaddingLeft, mPaddingTop - paint.ascent(), paint);
        if (focused) c.drawRect(mPaddingLeft + at, mPaddingTop, mPaddingLeft + at + 2 * DP, mPaddingTop + lineHeight(), p);
        c.restore();
    }
}

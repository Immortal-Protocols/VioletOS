package android.widget;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.util.AttributeSet;
import android.view.Gravity;

public class Button extends TextView {
    private final Paint plate = new Paint(Paint.ANTI_ALIAS_FLAG);

    public Button(Context c) { this(c, null); }
    public Button(Context c, AttributeSet given) {
        super(c, given);
        setGravity(Gravity.CENTER);
        setTypeface(Typeface.DEFAULT_BOLD);
        setTextSize(0, 36);
        setTextColor(0xffffffff);
        setPadding(36, 28, 36, 28);
    }
    @Override protected void onDraw(Canvas c) {
        plate.setColor(isPressed() ? 0xff4a2fb0 : 0xff6c4cf0);
        c.drawRoundRect(0, 0, getWidth(), getHeight(), 24, 24, plate);
        super.onDraw(c);
    }
}

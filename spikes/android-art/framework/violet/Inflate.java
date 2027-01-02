package violet;

import android.view.LayoutInflater;
import android.view.View;
import android.view.ViewGroup;
import java.util.ArrayDeque;

/** Reads a layout file: a tag is a view, and what is inside it are its children. */
public final class Inflate {
    public static View read(LayoutInflater in, Axml x, ViewGroup root) {
        ArrayDeque<View> open = new ArrayDeque<>();
        View first = null;
        for (int e; (e = x.next()) != Axml.DONE;) {
            if (e == Axml.END) { if (!open.isEmpty()) open.pop(); continue; }
            if (x.name().equals("requestFocus")) { open.peek().requestFocus(); open.push(open.peek()); continue; }
            View v = in.createView(x.name(), x);
            ViewGroup into = open.isEmpty() ? root : (ViewGroup) open.peek();
            v.setLayoutParams(into == null ? new ViewGroup.MarginLayoutParams(x) : into.generateLayoutParams(x));
            x.leftOver();
            if (first == null) first = v; else into.addView(v);
            open.push(v);
        }
        return first;
    }

    private Inflate() {}
}

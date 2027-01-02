package android.view;

import android.content.Context;
import android.util.AttributeSet;
import java.lang.reflect.InvocationTargetException;
import violet.Apk;
import violet.Axml;
import violet.Inflate;

/** Makes the views a compiled layout describes. */
public class LayoutInflater {
    private final Context context;

    private LayoutInflater(Context c) { context = c; }
    public static LayoutInflater from(Context c) { return new LayoutInflater(c); }

    public View inflate(int layout, ViewGroup root) { return inflate(layout, root, root != null); }
    /** With a root it takes its layout parameters from it, and is added to it if asked; then the root comes back. */
    public View inflate(int layout, ViewGroup root, boolean attach) {
        View v = Inflate.read(this, Apk.current.xml(layout), root);
        if (root == null || !attach) return v;
        root.addView(v);
        return root;
    }

    /** A tag without a package is one of Android's: in android.widget, or android.view. */
    public final View createView(String name, Axml at) {
        String[] places = name.indexOf('.') >= 0 ? new String[] {""} : new String[] {"android.widget.", "android.view."};
        for (String place : places) {
            Class<?> type;
            try {
                type = Class.forName(place + name, true, getClass().getClassLoader());
            } catch (ClassNotFoundException e) {
                continue;
            }
            try {
                return (View) type.getConstructor(Context.class, AttributeSet.class).newInstance(context, at);
            } catch (InvocationTargetException e) {
                throw new IllegalStateException(name + " in a layout", e.getCause());
            } catch (ReflectiveOperationException e) {
                throw new IllegalStateException(name + " in a layout", e);
            }
        }
        throw new IllegalStateException("not supported: the view " + name);
    }
}

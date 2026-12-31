package android.content.res;

import violet.Apk;

/** The app's own resources. */
public class Resources {
    public String getString(int id) { return Apk.current.string(id); }
    public CharSequence getText(int id) { return getString(id); }
}

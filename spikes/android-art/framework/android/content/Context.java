package android.content;

import android.content.res.Resources;

public abstract class Context {
    private static final Resources RESOURCES = new Resources();

    public Resources getResources() { return RESOURCES; }
    public final String getString(int id) { return RESOURCES.getString(id); }
    public String getPackageName() { return violet.Apk.current.packageName(); }
}

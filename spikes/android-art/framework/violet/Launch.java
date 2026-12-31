package violet;

import android.app.Activity;

/** Opens the APK in this bundle as Home would on Android: by the launcher activity its manifest names. */
public final class Launch {
    public static void main(String[] args) throws Exception {
        Apk apk = Apk.current = new Apk(System.getenv("DEX_HOME") + "/app.apk");
        if (apk.launcher() == null) throw new IllegalStateException(apk.packageName() + " has no launcher activity");
        System.out.println("apk: " + apk.packageName() + ", \"" + apk.label() + "\", opens " + apk.launcher());
        Host.run(Class.forName(apk.launcher()).asSubclass(Activity.class), apk.label());
    }

    private Launch() {}
}

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.file.Files;
import java.util.Map;
import java.util.TreeMap;

/** What the spike checks of ART on VioletOS; run.py reads these lines. */
public class Main {
    interface Greeter { String greet(String who); }

    interface Attempt { void run() throws Exception; }

    static void refused(String what, Attempt attempt) {
        try {
            attempt.run();
            System.out.println("dex: " + what + " ALLOWED");
        } catch (Exception e) {
            System.out.println("dex: " + what + " refused: " + e.getMessage());
        }
    }

    static int fib(int n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }

    /** Opens the activity, and runs the checks beside it once its first frame is up. */
    public static void main(String[] args) throws Exception {
        violet.Host.shown = () -> new Thread(() -> {
            try {
                checks(args);
                System.out.println("dex: checks done");
            } catch (Throwable e) {
                e.printStackTrace();
                System.out.println("dex: checks failed: " + e);
            }
        }).start();
        violet.Host.run(SketchActivity.class, null);
    }

    static void checks(String[] args) throws Exception {
        Greeter g = who -> "hello from a .dex on " + who;
        System.out.println("dex: " + g.greet(System.getProperty("java.vm.name") + ", " + System.getProperty("os.arch")));

        Map<String, Integer> words = new TreeMap<>();
        for (String w : "the quick fox and the lazy dog and the end".split(" ")) words.merge(w, 1, Integer::sum);
        System.out.println("dex: collections " + words);

        // An implicit null check: a real SIGSEGV that ART's handler turns into an exception.
        try {
            int[] none = args.length > 99 ? args.length > 100 ? new int[1] : null : null;
            System.out.println("dex: null check MISSED " + none.length);
        } catch (NullPointerException e) {
            System.out.println("dex: null pointer caught");
        }

        int[] sum = new int[1];
        Thread[] threads = new Thread[4];
        for (int i = 0; i < threads.length; i++) {
            threads[i] = new Thread(() -> { for (int k = 0; k < 1000; k++) synchronized (sum) { sum[0]++; } });
            threads[i].start();
        }
        for (Thread t : threads) t.join();
        System.out.println("dex: 4 threads counted " + sum[0]);

        // 64 MiB of garbage through a 48 MiB heap.
        byte[][] junk = new byte[16][];
        for (int i = 0; i < 1024; i++) junk[i & 15] = new byte[65536];
        System.gc();
        System.out.println("dex: garbage collected, heap " + (Runtime.getRuntime().totalMemory() >> 10) + " KiB");

        System.out.println("dex: ICU upper " + "straße".toUpperCase(java.util.Locale.GERMANY) + ", format " + String.format("%,.2f", 1234567.891));

        File f = new File("/tmp/dex.txt");
        Files.write(f.toPath(), "kept".getBytes());
        System.out.println("dex: file read back " + new String(Files.readAllBytes(f.toPath())));
        // What a bundle without capabilities may not do, whichever language asks.
        refused("microphone", () -> new FileInputStream("/dev/violet/mic").close());
        refused("network", () -> new Socket().connect(new InetSocketAddress("192.0.2.1", 80), 3000));
        refused("its own code", () -> new FileOutputStream(System.getenv("DEX_HOME") + "/classes.dex", true).close());

        long t = System.nanoTime();
        int r = fib(27);
        System.out.println("dex: fib(27) = " + r + " in " + (System.nanoTime() - t) / 1000000 + " ms");
    }
}

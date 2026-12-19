package dev.northstar.companion;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.RandomAccessFile;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import net.minecraft.client.Minecraft;

/**
 * The private line to the launcher that started this game: a Windows named pipe for the current user. Its name and key
 * come from the launcher through the environment of this process. Nothing received from a server ever gets here.
 */
final class Link {
    static final Link MAIN = new Link("main"), PICTURES = new Link("pictures"), BADGES = new Link("badges");
    private static final int PROTOCOL = 1, LIMIT = 8 << 20;

    private final ExecutorService worker;
    private RandomAccessFile pipe;

    private Link(String name) {
        worker = Executors.newSingleThreadExecutor(r -> {
            Thread t = new Thread(r, "NorthstarClient companion " + name);
            t.setDaemon(true);
            return t;
        });
    }

    static boolean started() { return System.getenv("NORTHSTAR_PIPE") != null && System.getenv("NORTHSTAR_KEY") != null; }

    /** Completes on the game's main thread. Fails when the launcher can't be reached. */
    CompletableFuture<JsonObject> ask(JsonObject question) {
        CompletableFuture<JsonObject> answer = new CompletableFuture<>();
        worker.execute(() -> {
            JsonObject got = null;
            Throwable wrong = null;
            try {
                got = exchange(question);
            } catch (IOException | RuntimeException e) {
                close();
                wrong = e;
            }
            JsonObject g = got;
            Throwable w = wrong;
            Minecraft.getInstance().execute(() -> { if (w == null) answer.complete(g); else answer.completeExceptionally(w); });
        });
        return answer;
    }

    private JsonObject exchange(JsonObject question) throws IOException {
        if (pipe == null) open();
        return say(question);
    }

    private void open() throws IOException {
        String name = System.getenv("NORTHSTAR_PIPE"), key = System.getenv("NORTHSTAR_KEY");
        if (name == null || key == null || !name.matches("northstar-[0-9a-f]{32}")) throw new IOException("This game was started without the launcher's private line.");
        for (int attempt = 0; pipe == null; attempt++) {
            try {
                pipe = new RandomAccessFile("\\\\.\\pipe\\" + name, "rw");
            } catch (IOException e) {
                // All lines are busy for a moment, or the launcher is closed.
                if (attempt >= 6) throw e;
                try { Thread.sleep(60); } catch (InterruptedException x) { throw new IOException(x); }
            }
        }
        JsonObject hello = new JsonObject();
        hello.addProperty("op", "hello");
        hello.addProperty("key", key);
        hello.addProperty("protocol", PROTOCOL);
        JsonObject answer = say(hello);
        if (!answer.get("ok").getAsBoolean()) throw new IOException(Shop.text(answer, "error"));
    }

    private JsonObject say(JsonObject question) throws IOException {
        pipe.write((question + "\n").getBytes(StandardCharsets.UTF_8));
        ByteArrayOutputStream line = new ByteArrayOutputStream();
        byte[] part = new byte[16384];
        while (true) {
            int n = pipe.read(part);
            if (n < 0) throw new IOException("The launcher closed the line.");
            boolean end = n > 0 && part[n - 1] == '\n';
            line.write(part, 0, end ? n - 1 : n);
            if (end) return JsonParser.parseString(line.toString(StandardCharsets.UTF_8)).getAsJsonObject();
            if (line.size() > LIMIT) throw new IOException("The answer is too long.");
        }
    }

    private void close() {
        if (pipe != null) try { pipe.close(); } catch (IOException ignored) { }
        pipe = null;
    }
}

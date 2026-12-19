import java.awt.image.BufferedImage;
import java.io.File;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;
import javax.imageio.ImageIO;

/** Finds the bright stars in the picture behind Minecraft's menus and draws the glare they get. Used by tools/menu.ps1. */
class Menu {
    /** The stars of the path and the Northstar: x, y, size of the glare, kind (2 gold, 1 path). Around them nothing is searched. */
    static final int[][] BIG = {{3285, 480, 2100, 2}, {2393, 1056, 620, 1}, {2917, 954, 720, 1}, {2790, 1418, 860, 1}, {1409, 2004, 700, 1}};

    public static void main(String[] a) throws Exception {
        BufferedImage p = ImageIO.read(new File(a[0]));
        int w = p.getWidth(), h = p.getHeight();
        float[] l = new float[w * h];
        for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) { int c = p.getRGB(x, y); l[y * w + x] = 0.3f * (c >> 16 & 255) + 0.59f * (c >> 8 & 255) + 0.11f * (c & 255); }
        List<double[]> found = new ArrayList<>();
        for (int y = 40; y < h - 40; y++) search: for (int x = 40; x < w - 40; x++) {
            float v = l[y * w + x];
            if (v < 110) continue;
            for (int j = -12; j <= 12; j++) for (int i = -12; i <= 12; i++) { float o = l[(y + j) * w + x + i]; if (o > v || o == v && (j < 0 || j == 0 && i < 0)) continue search; }
            // A star stands alone: everything around it is dark. That leaves out lines, the avatar and the big stars.
            double ring = 0, most = 0;
            for (int k = 0; k < 32; k++) { float o = l[(y + (int) Math.round(30 * Math.sin(k * Math.PI / 16 + 0.1))) * w + x + (int) Math.round(30 * Math.cos(k * Math.PI / 16 + 0.1))]; ring += o / 32; most = Math.max(most, o); }
            if (v - ring < 70 || most - ring > 0.3 * (v - ring)) continue;
            for (int[] b : BIG) if (Math.hypot(x - b[0], y - b[1]) < (b[3] == 2 ? 520 : 200)) continue search;
            if (x > 1230 && x < 1600 && y > 1690) continue;
            double sum = 0, r = 0, g = 0, u = 0;
            for (int j = -8; j <= 8; j++) for (int i = -8; i <= 8; i++) { double o = Math.max(0, l[(y + j) * w + x + i] - ring); sum += o; int c = p.getRGB(x + i, y + j); r += o * (c >> 16 & 255); g += o * (c >> 8 & 255); u += o * (c & 255); }
            double m = Math.max(r, Math.max(g, u));
            found.add(new double[]{x, y, sum, r / m, g / m, u / m});
        }
        found.sort((x, y) -> Double.compare(y[2], x[2]));
        StringBuilder s = new StringBuilder("# x y size kind color, in pixels of menu.jpg. Made by tools/menu.ps1\n");
        for (int[] b : BIG) s.append(b[0]).append(' ').append(b[1]).append(' ').append(b[2]).append(' ').append(b[3]).append(b[3] == 2 ? " ffd98a\n" : " cfe6ff\n");
        for (double[] f : found.subList(0, Math.min(70, found.size()))) s.append(String.format("%d %d %d 0 %02x%02x%02x%n", (int) f[0], (int) f[1], (int) Math.max(110, Math.min(330, 12 * Math.pow(f[2], 0.36))), (int) (255 * f[3]), (int) (255 * f[4]), (int) (255 * f[5])).replace("\r", ""));
        Files.writeString(new File(a[1], "stars.txt").toPath(), s);
        System.out.println(found.size() + " stars");

        int n = 512;
        BufferedImage glare = new BufferedImage(n, n, BufferedImage.TYPE_INT_ARGB);
        for (int y = 0; y < n; y++) for (int x = 0; x < n; x++) {
            double i = (x + 0.5) / n * 2 - 1, j = (y + 0.5) / n * 2 - 1, r = Math.hypot(i, j), d = (i + j) / Math.sqrt(2), e = (i - j) / Math.sqrt(2), end = Math.max(0, 1 - r);
            double k = 0.95 * Math.exp(-r * r / 0.0016) + 0.36 * Math.exp(-r / 0.085) + 0.85 * (ray(i, j) + ray(j, i)) + 0.30 * (ray(d * 1.9, e * 1.3) + ray(e * 1.9, d * 1.3));
            glare.setRGB(x, y, (int) Math.round(255 * Math.min(1, k * Math.min(1, end * 4))) << 24 | 0xFFFFFF);
        }
        ImageIO.write(glare, "png", new File(a[1], "glare.png"));

        // The same for small stars on the buttons: thicker, or its rays would vanish at that size.
        BufferedImage spark = new BufferedImage(64, 64, BufferedImage.TYPE_INT_ARGB);
        for (int y = 0; y < 64; y++) for (int x = 0; x < 64; x++) {
            double i = (x + 0.5) / 32 - 1, j = (y + 0.5) / 32 - 1, r = Math.hypot(i, j), p1 = Math.max(0, 1 - Math.abs(i)), p2 = Math.max(0, 1 - Math.abs(j));
            double k = 1.1 * Math.exp(-r * r / 0.022) + 0.40 * Math.exp(-r / 0.22) + 0.95 * (Math.pow(p1, 1.5) * Math.exp(-Math.pow(j / (0.02 + 0.075 * p1), 2)) + Math.pow(p2, 1.5) * Math.exp(-Math.pow(i / (0.02 + 0.075 * p2), 2)));
            spark.setRGB(x, y, byteOf(255 * Math.min(1, k) * Math.min(1, 5 * Math.max(0, 1 - r))) << 24 | 0xFFFFFF);
        }
        ImageIO.write(spark, "png", new File(a[1], "spark.png"));

        // The cloud inside the buttons: dark enough for white text, with a few faint stars.
        BufferedImage cloud = new BufferedImage(1024, 256, BufferedImage.TYPE_INT_RGB);
        for (int y = 0; y < 256; y++) for (int x = 0; x < 1024; x++) {
            double warp = fbm(x / 170.0 + 40, y / 120.0), k = fbm(x / 110.0 + 2.2 * warp, y / 75.0 + 1.6 * warp + 9), hue = fbm(x / 210.0 + 90, y / 150.0 + 3), v = Math.pow(Math.max(0, (k - 0.28) / 0.5), 1.5);
            double red = 44 + v * (44 + 84 * hue), green = 58 + v * (70 - 26 * hue), blue = 112 + v * (104 + 10 * hue);
            cloud.setRGB(x, y, byteOf(red) << 16 | byteOf(green) << 8 | byteOf(blue));
        }
        java.util.Random random = new java.util.Random(7);
        for (int i = 0; i < 420; i++) { int x = 1 + random.nextInt(1022), y = 1 + random.nextInt(254); double v = 0.25 + 0.75 * Math.pow(random.nextDouble(), 3); for (int[] o : new int[][]{{0, 0, 100}, {1, 0, 35}, {-1, 0, 35}, {0, 1, 35}, {0, -1, 35}}) { int c = cloud.getRGB(x + o[0], y + o[1]); double q = v * o[2] / 100; cloud.setRGB(x + o[0], y + o[1], byteOf((c >> 16 & 255) + 205 * q) << 16 | byteOf((c >> 8 & 255) + 220 * q) << 8 | byteOf((c & 255) + 200 * q)); } }
        ImageIO.write(cloud, "png", new File(a[1], "nebula.png"));
    }
    static int byteOf(double v) { return (int) Math.max(0, Math.min(255, Math.round(v))); }
    static double hash(int x, int y) { int n = x * 374761393 + y * 668265263; n = (n ^ n >>> 13) * 1274126177; return ((n ^ n >>> 16) & 0xFFFF) / 65535.0; }
    static double noise(double x, double y) { int i = (int) Math.floor(x), j = (int) Math.floor(y); double u = x - i, v = y - j; u = u * u * (3 - 2 * u); v = v * v * (3 - 2 * v); return (hash(i, j) * (1 - u) + hash(i + 1, j) * u) * (1 - v) + (hash(i, j + 1) * (1 - u) + hash(i + 1, j + 1) * u) * v; }
    static double fbm(double x, double y) { double s = 0, a = 0.5; for (int i = 0; i < 5; i++) { s += a * noise(x, y); x = x * 2.03 + 7.1; y = y * 2.03 + 3.7; a /= 2; } return s; }
    /** A ray along the first axis that gets thinner and fainter. */
    static double ray(double along, double across) { double t = Math.max(0, 1 - Math.abs(along)); return Math.pow(t, 2.6) * Math.exp(-Math.pow(across / (0.004 + 0.013 * t), 2)); }
}
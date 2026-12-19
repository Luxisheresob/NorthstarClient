import java.awt.BasicStroke;
import java.awt.Color;
import java.awt.Graphics2D;
import java.awt.RenderingHints;
import java.awt.geom.Line2D;
import java.awt.geom.Path2D;
import java.awt.image.BufferedImage;
import java.io.File;
import javax.imageio.ImageIO;

/**
 * Draws the badge of NorthstarClient players: the path of stars from the menu background, as a zigzag that ends at the
 * golden one. Four pixels for each pixel of Minecraft's font. Usage: java tools/film/Badge.java badge.png
 */
class Badge {
    static final double[][] STARS = {{7, 28.5, 7}, {20, 9.5, 8}, {33, 27, 8}, {48, 12.5, 12}};

    public static void main(String[] a) throws Exception {
        int w = 60, h = 36, k = 8;
        BufferedImage big = new BufferedImage(w * k, h * k, BufferedImage.TYPE_INT_ARGB);
        Graphics2D g = big.createGraphics();
        g.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON);
        g.scale(k, k);
        g.setStroke(new BasicStroke(4.6f, BasicStroke.CAP_ROUND, BasicStroke.JOIN_ROUND));
        g.setColor(new Color(0x8FB8FF));
        for (int i = 1; i < STARS.length; i++) g.draw(new Line2D.Double(STARS[i - 1][0], STARS[i - 1][1], STARS[i][0], STARS[i][1]));
        for (int i = 0; i < STARS.length; i++) {
            boolean gold = i == STARS.length - 1;
            g.setColor(new Color(gold ? 0xFFC94D : 0xA9CBFF));
            g.fill(star(STARS[i][0], STARS[i][1], STARS[i][2], 0.68));
            g.setColor(new Color(gold ? 0xFFF0BF : 0xFFFFFF));
            g.fill(star(STARS[i][0], STARS[i][1], STARS[i][2] * 0.66, 0.74));
        }
        g.dispose();
        // Averaged by hand, so that half-covered pixels keep their colour instead of turning dark.
        BufferedImage out = new BufferedImage(w, h, BufferedImage.TYPE_INT_ARGB);
        for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) {
            double al = 0, r = 0, gr = 0, b = 0;
            for (int j = 0; j < k * k; j++) { int c = big.getRGB(x * k + j % k, y * k + j / k), q = c >>> 24; al += q; r += q * (c >> 16 & 255); gr += q * (c >> 8 & 255); b += q * (c & 255); }
            if (al > 0) out.setRGB(x, y, (int) Math.round(al / (k * k)) << 24 | (int) (r / al) << 16 | (int) (gr / al) << 8 | (int) (b / al));
        }
        ImageIO.write(out, "png", new File(a[0]));
    }
    static Path2D star(double x, double y, double r, double p) {
        Path2D s = new Path2D.Double();
        for (int i = 0; i < 360; i++) {
            double t = Math.toRadians(i), c = Math.cos(t), n = Math.sin(t), q = r / Math.pow(Math.pow(Math.abs(c), p) + Math.pow(Math.abs(n), p), 1 / p);
            if (i == 0) s.moveTo(x + q * c, y + q * n); else s.lineTo(x + q * c, y + q * n);
        }
        s.closePath();
        return s;
    }
}

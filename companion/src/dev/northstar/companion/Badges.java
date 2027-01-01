package dev.northstar.companion;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.KeyFactory;
import java.security.PublicKey;
import java.security.Signature;
import java.security.spec.X509EncodedKeySpec;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.inventory.AbstractContainerScreen;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.Identifier;
import net.minecraft.server.packs.PackLocationInfo;
import net.minecraft.server.packs.PackResources;
import net.minecraft.server.packs.PathPackResources;
import net.minecraft.server.packs.repository.PackSource;
import net.minecraft.util.SignatureValidator;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.ProfileKeyPair;
import net.minecraft.world.entity.player.ProfilePublicKey;

/**
 * A small path of stars in front of the names of players who use NorthstarClient, for those who switched it on.
 *
 * Only names that Minecraft shows anyway get it. The launcher reads and writes the list; nothing is added to what goes to
 * the game server. Each entry is proven: it carries the player's public key with Mojang's signature, as every server gets
 * it, and a signature made with the private key, which never leaves this game. So nobody can give the badge to others.
 */
public final class Badges {
    /** "on": with the list, for everybody. "own": this version has no list, so only the player's own name gets the badge. */
    private static final boolean ON = "on".equals(System.getenv("NORTHSTAR_BADGE")), OWN = ON || "own".equals(System.getenv("NORTHSTAR_BADGE"));
    private static final int BATCH = 10;
    private static final long MINUTE = 60_000;
    private static final Identifier FONT = Identifier.fromNamespaceAndPath("northstar_companion", "badge");
    private static final Component STARS = Component.literal("\ue000 ").withStyle(Style.EMPTY.withFont(new FontDescription.Resource(FONT)).withColor(0xFFFFFF).withoutShadow());

    private record Seen(boolean star, long until) { }
    private static final Map<UUID, Seen> SEEN = new ConcurrentHashMap<>();
    /** Players whose names are on the screen and who were not looked up yet. */
    private static final Set<UUID> WANTED = ConcurrentHashMap.newKeySet();
    private static boolean asking, inside, readable;
    private static long nextLook, nextShare;
    // Changed by the test driver only.
    private static boolean everywhere;
    private static SignatureValidator root;

    private Badges() { }

    /** On a multiplayer server. Worlds of one's own are nobody's business. */
    private static boolean playing() { Minecraft mc = Minecraft.getInstance(); return mc.getConnection() != null && mc.level != null && (everywhere || !mc.hasSingleplayerServer()); }

    /** The name with the badge, or unchanged. */
    public static Component mark(UUID id, Component name) {
        if (!OWN || name == null) return name;
        // This game knows who plays it, so the player's own badge needs no list.
        boolean me = mine(id);
        if (!me && (!ON || !playing())) return name;
        if (!readable && !(readable = Minecraft.getInstance().getResourceManager().getResource(FONT.withPath("font/badge.json")).isPresent())) return name;
        if (me) return Component.empty().append(STARS).append(name);
        Seen s = SEEN.get(id);
        // Accounts from Mojang have IDs of version 4. Everything else is made up by a server.
        if ((s == null || System.currentTimeMillis() > s.until) && id.version() == 4 && WANTED.size() < 200) WANTED.add(id);
        return s != null && s.star ? Component.empty().append(STARS).append(name) : name;
    }

    private static boolean mine(UUID id) { Minecraft mc = Minecraft.getInstance(); return id.equals(mc.getUser().getProfileId()) || mc.player != null && id.equals(mc.player.getUUID()); }
    /** Minecraft leaves out the name of whoever the camera follows. Seen from outside, the player's own name shows, but not on the figure in the inventory. */
    public static boolean named(Entity e) { Minecraft mc = Minecraft.getInstance(); return OWN && e == mc.player && !mc.options.getCameraType().isFirstPerson() && !(mc.gui.screen() instanceof AbstractContainerScreen<?>); }

    public static void tick() {
        if (!ON || !Link.started()) return;
        if (!playing()) {
            if (inside) { inside = false; SEEN.clear(); WANTED.clear(); nextShare = 0; Link.BADGES.ask(Shop.op("badge_leave")).exceptionally(e -> null); }
            return;
        }
        inside = true;
        long now = System.currentTimeMillis();
        if (now >= nextShare) {
            nextShare = now + 5 * MINUTE;
            Minecraft mc = Minecraft.getInstance();
            UUID me = mc.getUser().getProfileId();
            mc.getProfileKeyPairManager().prepareKeyPair().thenAcceptAsync(k -> k.ifPresent(p -> share(me, p)), mc).exceptionally(e -> null);
        }
        if (!asking && now >= nextLook && !WANTED.isEmpty()) look(now);
    }

    private static byte[] statement(UUID id, long expires) { return ("NorthstarClient badge 1\n" + id + "\n" + expires).getBytes(StandardCharsets.UTF_8); }
    private static String plain(UUID id) { return id.toString().replace("-", ""); }

    private static void share(UUID id, ProfileKeyPair pair) {
        try {
            ProfilePublicKey.Data d = pair.publicKey().data();
            long expires = d.expiresAt().toEpochMilli();
            Signature s = Signature.getInstance("SHA256withRSA");
            s.initSign(pair.privateKey());
            s.update(statement(id, expires));
            Base64.Encoder b = Base64.getEncoder();
            JsonObject q = Shop.op("badge_share");
            q.addProperty("id", plain(id));
            q.addProperty("e", expires);
            q.addProperty("k", b.encodeToString(d.key().getEncoded()));
            q.addProperty("m", b.encodeToString(d.keySignature()));
            q.addProperty("s", b.encodeToString(s.sign()));
            Link.BADGES.ask(q).whenComplete((a, e) -> { if (e == null && Shop.flag(a, "ok")) SEEN.remove(id); else nextShare = Math.min(nextShare, System.currentTimeMillis() + MINUTE); });
        } catch (GeneralSecurityException ignored) {
            // Without a usable key there is nothing to show.
        }
    }

    private static void look(long now) {
        List<UUID> ids = new ArrayList<>(WANTED).subList(0, Math.min(BATCH, WANTED.size()));
        ids.forEach(WANTED::remove);
        JsonArray list = new JsonArray();
        ids.forEach(i -> list.add(plain(i)));
        JsonObject q = Shop.op("badge_look");
        q.add("ids", list);
        asking = true;
        nextLook = now + 500;
        Link.BADGES.ask(q).whenComplete((a, e) -> {
            asking = false;
            boolean good = e == null && Shop.flag(a, "ok");
            long t = System.currentTimeMillis();
            if (!good) nextLook = t + MINUTE / 2;
            for (UUID id : ids) {
                boolean star = good && proven(id, Shop.object(Shop.object(a, "found"), plain(id)));
                SEEN.put(id, new Seen(star, t + (star ? 5 : good ? 3 : 1) * MINUTE));
            }
        });
    }

    /** Whether this entry was made by the owner of this account. The list itself is not trusted. */
    private static boolean proven(UUID id, JsonObject entry) {
        if (entry == null) return false;
        try {
            SignatureValidator mojang = root != null ? root : Minecraft.getInstance().services().profileKeySignatureValidator();
            if (mojang == null) return false;
            Base64.Decoder b = Base64.getDecoder();
            long expires = Shop.number(entry, "e");
            PublicKey key = KeyFactory.getInstance("RSA").generatePublic(new X509EncodedKeySpec(b.decode(Shop.text(entry, "k"))));
            ProfilePublicKey.Data d = new ProfilePublicKey.Data(Instant.ofEpochMilli(expires), key, b.decode(Shop.text(entry, "m")));
            if (d.hasExpired()) return false;
            ProfilePublicKey.createValidated(mojang, id, d);
            Signature s = Signature.getInstance("SHA256withRSA");
            s.initVerify(key);
            s.update(statement(id, expires));
            return s.verify(b.decode(Shop.text(entry, "s")));
        } catch (Exception e) {
            return false;
        }
    }

    /** Fabric alone does not show a mod's own files to Minecraft, and fonts can't be added in any other way. */
    public static List<PackResources> withFont(List<PackResources> packs) {
        if (!OWN) return packs;
        return FabricLoader.getInstance().getModContainer("northstar_companion").map(m -> {
            List<PackResources> all = new ArrayList<>(packs);
            all.add(new PathPackResources(new PackLocationInfo("northstar_companion", Component.literal("NorthstarClient"), PackSource.BUILT_IN, Optional.empty()), m.getRootPaths().get(0)));
            return all;
        }).orElse(packs);
    }
}
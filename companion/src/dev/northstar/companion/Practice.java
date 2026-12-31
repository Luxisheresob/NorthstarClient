package dev.northstar.companion;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.mojang.blaze3d.platform.InputConstants;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;
import java.util.Locale;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.component.DataComponents;
import net.minecraft.tags.ItemTags;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.boss.enderdragon.EndCrystal;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.CrossbowItem;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.alchemy.PotionContents;
import net.minecraft.world.level.block.RespawnAnchorBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.Vec3;
import org.slf4j.LoggerFactory;

/**
 * Times the player's own moves, like a stopwatch, and keeps the results. It only looks at what the player has already
 * done: it presses nothing, changes nothing that is sent to a server, gives no sign of when to hit, and says nothing
 * about other players. The results stay in the profile's own folder.
 */
public final class Practice {
    enum Style {
        SWORD("Sword and axe"), MACE("Mace"), CRYSTAL("Crystal"), CART("Cart"), UHC("UHC"), SMP("Pot and SMP");
        final String title;
        Style(String title) { this.title = title; }
        List<Move> moves() { List<Move> l = new ArrayList<>(); for (Move m : Move.values()) if (m.style == this) l.add(m); return l; }
    }
    enum Move {
        BOW(Style.CART, "Insta cart", "Shoot a bow, place a rail and put a TNT minecart on it, in any order. The time runs from the first of these to the last. It worked when the cart explodes."),
        CROSSBOW(Style.CART, "Crossbow cart", "Place a rail, put a TNT minecart on it and shoot a crossbow, in any order, with a fire in between if you use one. The time runs from the first of these to the last. It worked when the cart explodes."),
        CRIT(Style.SWORD, "Crit", "Hit something while you are in the air. It is a crit when you are falling, not sprinting, and your weapon is more than 90% ready. The time runs from the top of your jump to your click."),
        SLAM(Style.MACE, "Stun slam", "Hit a raised shield with an axe, then the same target with a mace while you have fallen more than 1.5 blocks. The time runs from one hit to the other."),
        HIT(Style.SWORD, "Hit timing", "Hit again within 3 seconds with a sword or an axe. The time is how long your weapon had been ready before you clicked, so 0 is perfect. Below 90% it was too early. These don't show up while you play."),
        COMBO(Style.SWORD, "Combo", "Hit the same target three times or more before you take damage yourself. It ends when you are hurt, change your target, or don't hit for 3 seconds. Hits with a weapon that isn't ready and hits on a shield don't count."),
        WTAP(Style.SWORD, "W-tap", "After a sprint hit, let go of forward and press it again before your next hit. The time is how long you let go. It worked when you were sprinting again at that hit."),
        BREAK(Style.SWORD, "Shield break", "Hit a raised shield with an axe, then the same target with a sword or an axe within 2 seconds. The time runs from one hit to the other."),
        WIND(Style.MACE, "Wind charge smash", "Use a wind charge, then hit with a mace after falling more than 1.5 blocks. The time runs from the wind charge to the hit."),
        GLIDE(Style.MACE, "Elytra smash", "Stop gliding in the air, then hit with a mace after falling more than 1.5 blocks. The time runs from the end of your glide to the hit."),
        SWAP(Style.MACE, "Swap to mace", "Switch to a mace and hit with it within a second, after falling more than 1.5 blocks. The time runs from switching to the hit. These don't show up while you play."),
        CRYSTAL(Style.CRYSTAL, "Crystal", "Place an end crystal and hit it. The time runs from placing to hitting. It worked when the crystal explodes."),
        OBSIDIAN(Style.CRYSTAL, "Obsidian crystal", "Place obsidian, put an end crystal on it and hit that. The time runs from the obsidian to your hit. It worked when the crystal explodes."),
        ANCHOR(Style.CRYSTAL, "Anchor", "Place a respawn anchor, charge it with glowstone and set it off. The time runs from placing it to setting it off. It worked when it explodes, so not in the Nether."),
        TOTEM(Style.CRYSTAL, "New totem", "When a totem saves you and your hands have no other, get the next one into your hand. The time runs from the pop until you hold the new one."),
        ROD(Style.UHC, "Rod to hit", "Cast a fishing rod, then hit with a sword or an axe within 2 seconds. The time runs from casting to the hit."),
        BUCKET(Style.UHC, "Bucket pick-up", "Pour out water or lava and take it back within 10 seconds. The time runs from pouring to picking it up."),
        CLUTCH(Style.UHC, "Water clutch", "Place water under yourself after falling 4 blocks or more. The time runs from placing it to landing. It worked when you landed in the water."),
        DRAW(Style.UHC, "Bow draw", "Draw a bow for at least half a second. The time is how long it had been fully drawn when you let go, so 0 is perfect. Before that, the arrow is weaker. These don't show up while you play."),
        POTION(Style.SMP, "Healing potion", "Throw a splash potion of healing while you are hurt. The time runs from switching to the potion to throwing it, or from one potion to the next. It worked when you got health back."),
        PEARL(Style.SMP, "Pearl to hit", "Throw an ender pearl and hit somebody within 5 seconds after it brought you there. The time runs from arriving to your first hit.");
        final Style style;
        final String title, how;
        Move(Style style, String title, String how) { this.style = style; this.title = title; this.how = how; }
        /** Not shown while playing, because there is one with nearly every hit. */
        boolean quiet() { return this == HIT || this == SWAP || this == DRAW; }
        /** Counted in hits, where more is better. */
        boolean hits() { return this == COMBO; }
        String amount(int n) { return n + (hits() ? " hits" : " ms"); }
        String none() { return switch (this) { case CRIT -> "No crit"; case HIT, DRAW -> "Early"; case TOTEM -> "No totem"; default -> "No time"; }; }
    }
    /** One try. Some wait for an explosion, or for health, before they count. */
    static final class Try {
        final Move move;
        final long at;
        /** Milliseconds, or hits in a combo, or -1 where there was nothing to time. */
        final int ms;
        String note;
        boolean ok, waits, best;
        /** How far it is from the average of the ten before it that worked, as text. Empty with fewer than three. */
        String against = "";
        Try(Move move, long at, int ms, boolean ok, String note) { this.move = move; this.at = at; this.ms = ms; this.ok = ok; this.note = note; }
        String value() { return ms < 0 ? move.none() : move.amount(ms); }
    }
    private static final class Log { final List<Try> tries = new ArrayList<>(); int best = -1; }
    private record Mark(String name, long time) { }
    private record Fuse(Try of, Vec3 at, long until) { }
    private record Heal(Try of, float had, long until) { }
    private static final class Card { final Try of; long since; Card(Try of, long since) { this.of = of; this.since = since; } }

    private static final boolean ON = "on".equals(System.getenv("NORTHSTAR_PRACTICE"));
    /** Its name is shown as it is: Fabric alone reads no translations from a mod. */
    private static final KeyMapping KEY = ON ? new KeyMapping("Practice (NorthstarClient)", InputConstants.KEY_Y, KeyMapping.Category.MISC) : null;
    static final String[] PLACES = {"Left", "Right", "Top left", "Top right", "Off"};
    private static final int KEEP = 300, CARDS = 3, WIDE = 128, MOST = 200, HIGH = 26;
    private static final long MS = 1_000_000L, SHOWN = 4500 * MS, FADE = 300 * MS;

    private static final Log[] LOGS = new Log[Move.values().length];
    private static final List<Mark> marks = new ArrayList<>();
    private static final List<Fuse> fuses = new ArrayList<>();
    private static final Deque<Card> cards = new ArrayDeque<>();
    static int place, version;
    private static long attacked, used, fell, landed, stunned, save;
    /** The last time each of these happened, or 0. */
    private static long picked, any, swapped, struck, sprinted, released, tapped, ready, chained, winded, glided, obsidian, crystal, anchor, glowstone, popped, rod, poured, clutch, touched, drawn, potion, pearl, arrived;
    private static int target = -1, held = -1, chainOn = -1, chain, tap = -1, hurt;
    private static boolean falling, dirty, wasReady, gliding, emptied;
    private static double height;
    private static String liquid;
    private static Vec3 cart, stood;
    private static final List<Heal> heals = new ArrayList<>();
    /** The move that was tried last since the screen was open. */
    static Move latest;
    static { for (int i = 0; i < LOGS.length; i++) LOGS[i] = new Log(); if (ON) { read(); Runtime.getRuntime().addShutdownHook(new Thread(() -> { if (dirty) write(text(copy())); }, "NorthstarClient practice")); } }

    private Practice() { }

    public static boolean on() { return ON; }

    // ---- what the player does ----
    /** Adds the key to Minecraft's list of controls. */
    public static KeyMapping[] keys(KeyMapping[] all) {
        if (!ON) return all;
        for (KeyMapping k : all) if (k == KEY) return all;
        KeyMapping[] more = java.util.Arrays.copyOf(all, all.length + 1);
        more[all.length] = KEY;
        return more;
    }
    /** A key or mouse button went down or up. The game acts on it in its next tick, up to 50 ms later, so the time is taken here. */
    public static void pressed(InputConstants.Key key, boolean down) {
        Minecraft mc = Minecraft.getInstance();
        if (!ON || mc == null || mc.options == null) return;
        long now = System.nanoTime();
        if (down) any = now;
        String name = key.getName();
        if (down && name.equals(mc.options.keyAttack.saveString())) attacked = now;
        if (name.equals(mc.options.keyUse.saveString())) used = now;
        if (down) for (KeyMapping k : mc.options.keyHotbarSlots) if (name.equals(k.saveString())) picked = now;
        if (name.equals(mc.options.keyUp.saveString())) {
            if (!down) released = sprinted != 0 && now - sprinted < 600 * MS ? now : 0;
            else if (released != 0) { if (now - released < 600 * MS) { tap = (int) ((now - released) / MS); tapped = now; } released = 0; }
        }
    }    /** When a button was pressed for what happens now, or now if it was held down. */
    private static long when(long press) { long now = System.nanoTime(); return now - press < 120 * MS ? press : now; }

    private static int ms(long from, long to) { return (int) (Math.max(0, to - from) / MS); }
    private static boolean within(long since, long t, long limit) { return since != 0 && t - since < limit * MS; }
    private static Try done(Move m, int ms, boolean ok, String note) { return new Try(m, System.currentTimeMillis(), ms, ok, note); }
    private static void waitFor(Try t, Vec3 at, long limit) { t.waits = true; fuses.add(new Fuse(t, at, System.nanoTime() + limit * MS)); add(t); }
    /** The slot can change in the same tick as the hit, so it is looked at before each. */
    private static void slot(Player p) { int s = p.getInventory().getSelectedSlot(); if (s != held) { held = s; swapped = when(picked); } }

    /** What the hand is about to do to a block, before the game uses the item up. */
    public static String part(Player p, InteractionHand hand, BlockHitResult at) {
        if (!ON || p.isSpectator()) return null;
        ItemStack s = p.getItemInHand(hand);
        BlockState b = p.level().getBlockState(at.getBlockPos());
        if (b.getBlock() instanceof RespawnAnchorBlock && !p.isSecondaryUseActive()) return s.is(Items.GLOWSTONE) && b.getValue(RespawnAnchorBlock.CHARGE) < 4 ? "Glowstone" : "Trigger";
        return s.is(ItemTags.RAILS) ? "Rail" : s.is(Items.TNT_MINECART) ? "Cart" : s.is(Items.FLINT_AND_STEEL) || s.is(Items.FIRE_CHARGE) ? "Fire"
            : s.is(Items.OBSIDIAN) ? "Obsidian" : s.is(Items.END_CRYSTAL) ? "Crystal" : s.is(Items.RESPAWN_ANCHOR) ? "Anchor" : null;
    }
    public static void placed(String part, InteractionResult result, BlockHitResult at) {
        if (part == null || !result.consumesAction()) return;
        long t = when(used);
        switch (part) {
            case "Obsidian" -> obsidian = t;
            case "Crystal" -> { crystal = t; if (!within(obsidian, t, 3000)) obsidian = 0; }
            case "Anchor" -> { anchor = t; glowstone = 0; }
            case "Glowstone" -> { if (glowstone == 0) glowstone = t; }
            case "Trigger" -> {
                if (within(anchor, t, 10_000) && glowstone != 0) waitFor(done(Move.ANCHOR, ms(anchor, t), false, "Glowstone +" + ms(anchor, glowstone) + ", set off +" + ms(glowstone, t)), Vec3.atCenterOf(at.getBlockPos()), 1500);
                anchor = glowstone = 0;
            }
            default -> { if (part.equals("Cart")) cart = at.getLocation(); step(part); }
        }
    }
    /** The player's own crystal: one that they placed in the last 3 seconds. */
    private static void crystal(Vec3 at, long t) {
        if (!within(crystal, t, 3000)) return;
        if (obsidian != 0) waitFor(done(Move.OBSIDIAN, ms(obsidian, t), false, "Crystal +" + ms(obsidian, crystal) + ", hit +" + ms(crystal, t)), at, 1500);
        else waitFor(done(Move.CRYSTAL, ms(crystal, t), false, "Place and hit"), at, 1500);
        crystal = obsidian = 0;
    }

    public static void use(Player p, ItemStack s) {
        if (!ON || p.isSpectator() || p.getCooldowns().isOnCooldown(s)) return;
        slot(p);
        long t = when(used);
        if (s.is(Items.CROSSBOW) && CrossbowItem.isCharged(s)) step("Crossbow");
        else if (s.is(Items.WIND_CHARGE)) winded = t;
        else if (s.is(Items.FISHING_ROD) && p.fishing == null) rod = t;
        else if (s.is(Items.ENDER_PEARL)) { pearl = t; arrived = 0; }
        else if (s.is(Items.SPLASH_POTION) && heals(s) && p.getHealth() < p.getMaxHealth() - 1.5f) {
            boolean next = within(potion, t, 1500) && potion >= swapped;
            if (next || within(swapped, t, 2000)) {
                Try n = done(Move.POTION, ms(next ? potion : swapped, t), false, next ? "After the last potion" : "After switching to it");
                n.waits = true;
                heals.add(new Heal(n, p.getHealth(), System.nanoTime() + 1500 * MS));
                add(n);
            }
            potion = t;
        }
    }
    private static boolean heals(ItemStack s) { PotionContents c = s.get(DataComponents.POTION_CONTENTS); if (c != null) for (MobEffectInstance e : c.getAllEffects()) if (e.is(MobEffects.INSTANT_HEALTH)) return true; return false; }

    /** Which bucket is about to be used. */
    public static String bucket(ItemStack s) { return !ON ? null : s.is(Items.WATER_BUCKET) ? "Water" : s.is(Items.LAVA_BUCKET) ? "Lava" : s.is(Items.BUCKET) ? "Empty" : null; }
    public static void poured(Player p, String bucket, InteractionResult result) {
        if (bucket == null || p.isSpectator() || !result.consumesAction()) return;
        long t = when(used);
        if (bucket.equals("Empty")) { if (within(poured, t, 10_000)) add(done(Move.BUCKET, ms(poured, t), true, liquid)); poured = 0; return; }
        poured = t;
        liquid = bucket;
        if (bucket.equals("Water") && !p.onGround() && !p.isInWater() && p.fallDistance >= 4) { clutch = t; touched = 0; height = p.fallDistance; }
    }

    /** A bow that was hardly drawn shoots nothing. */
    public static void release(Player p) {
        if (!ON || !p.getUseItem().is(Items.BOW) || p.getTicksUsingItem() < 3) return;
        step("Bow");
        int n = p.getTicksUsingItem();
        if (n >= 10) add(n >= 20 ? done(Move.DRAW, drawn == 0 ? 0 : ms(drawn, when(used)), true, "Full power") : done(Move.DRAW, -1, false, "Drawn for " + n * 50 + " of 1000 ms"));
    }
    private static boolean has(String name) { for (Mark m : marks) if (m.name.equals(name)) return true; return false; }
    private static void step(String name) {
        long t = when(used);
        if (!marks.isEmpty()) {
            Mark last = marks.get(marks.size() - 1);
            t = Math.max(t, last.time);
            if (t - last.time > 3000 * MS) marks.clear();
            else if (last.name.equals(name)) marks.remove(marks.size() - 1); // Done again right away: only the last one counts.
            else if (has(name)) marks.clear();
        }
        marks.add(new Mark(name, t));
        if (!has("Rail") || !has("Cart") || !has("Bow") && !has("Crossbow")) return;
        StringBuilder how = new StringBuilder(marks.get(0).name);
        for (int i = 1; i < marks.size(); i++) how.append(", ").append(marks.get(i).name.toLowerCase(Locale.ROOT)).append(" +").append((marks.get(i).time - marks.get(i - 1).time) / MS);
        Try n = done(has("Bow") ? Move.BOW : Move.CROSSBOW, ms(marks.get(0).time, t), false, how.toString());
        marks.clear();
        waitFor(n, cart, 3000);
    }
    public static void explosion(Vec3 at) {
        for (Fuse f : fuses) if (f.at.distanceTo(at) < 4) {
            fuses.remove(f);
            f.of.waits = false;
            f.of.ok = true;
            for (Card c : cards) if (c.of == f.of) c.since = System.nanoTime();
            count(f.of);
            return;
        }
    }

    /** A totem saved the player. */
    public static void popped(Entity e) { if (ON && e != null && e == Minecraft.getInstance().player) { popped = System.nanoTime(); emptied = false; } }

    public static void attack(Player p, Entity e) {
        if (!ON || p.isSpectator()) return;
        slot(p);
        long t = when(attacked);
        if (e instanceof EndCrystal) { crystal(e.position(), t); return; }
        if (!(e instanceof LivingEntity hit)) return;
        ItemStack held = p.getMainHandItem();
        boolean blade = held.is(ItemTags.SWORDS) || held.is(ItemTags.AXES), mace = held.is(Items.MACE), stopped = hit.isBlocking();
        boolean smash = p.fallDistance > 1.5 && !p.isFallFlying(), same = target == e.getId() && within(stunned, t, 2000);
        float power = p.getAttackStrengthScale(0.5f);
        String charge = "Weapon " + (int) (power * 100) + "% ready", drop = String.format(Locale.ROOT, "Fell %.1f blocks", p.fallDistance);
        rhythm(p, e, t, blade, stopped, power, charge);
        if (held.is(ItemTags.AXES) && stopped) { stunned = t; target = e.getId(); return; }
        if (mace && smash && within(swapped, t, 1000)) add(done(Move.SWAP, ms(swapped, t), true, drop));
        if (mace && same) {
            target = -1;
            add(done(Move.SLAM, ms(stunned, t), smash, smash ? drop : drop.replace("Fell", "Fell only")));
            return;
        }
        if (mace && smash) {
            if (within(glided, t, 5000) && glided > winded) add(done(Move.GLIDE, ms(glided, t), true, drop));
            else if (within(winded, t, 6000)) add(done(Move.WIND, ms(winded, t), true, drop));
            glided = winded = 0;
            return;
        }
        if (blade && same && !stopped) { target = -1; add(done(Move.BREAK, ms(stunned, t), true, charge)); }
        if (blade && within(rod, t, 2000)) add(done(Move.ROD, ms(rod, t), true, charge));
        if (within(arrived, t, 5000)) add(done(Move.PEARL, ms(arrived, t), true, charge));
        rod = arrived = 0;
        if (stopped || p.getAbilities().flying || p.isFallFlying() || p.isInWater() || p.onClimbable() || p.isPassenger() || p.isMobilityRestricted()) return;
        // A hit from the ground is not a try, unless it came just after landing.
        if (p.onGround() && t - landed > 200 * MS) return;
        String why = p.onGround() ? "You had landed" : p.fallDistance <= 0 ? "Still going up" : p.isSprinting() ? "Still sprinting" : power <= 0.9f ? charge : null;
        add(done(Move.CRIT, why == null ? ms(fell, t) : -1, why == null, why == null ? charge : why));
    }
    /** What one hit says together with the one before: how well it was timed, the W-tap in between, and the combo. */
    private static void rhythm(Player p, Entity e, long t, boolean blade, boolean stopped, float power, String charge) {
        if (tap >= 0 && within(tapped, t, 1500)) add(done(Move.WTAP, tap, p.isSprinting(), p.isSprinting() ? "Sprinting at your next hit" : "Not sprinting at your next hit"));
        tap = -1;
        sprinted = p.isSprinting() ? t : 0;
        if (blade && within(struck, t, 3000)) add(power < 0.9f ? done(Move.HIT, -1, false, charge) : done(Move.HIT, ready > struck ? ms(ready, t) : 0, true, charge));
        struck = t;
        if (stopped || power < 0.9f) return;
        if (chainOn != e.getId()) ended("You changed your target");
        chainOn = e.getId();
        chained = t;
        chain++;
    }
    private static void ended(String why) { if (chain >= 3) add(done(Move.COMBO, chain, true, why)); chain = 0; chainOn = -1; }

    private static boolean totem(ItemStack s) { return s.is(Items.TOTEM_OF_UNDYING); }
    private static void forget() {
        marks.clear(); fuses.clear(); heals.clear(); cards.clear();
        falling = gliding = false;
        target = held = tap = -1;
        chain = hurt = 0;
        swapped = struck = sprinted = released = winded = glided = obsidian = crystal = anchor = popped = rod = poured = clutch = potion = pearl = arrived = 0;
        stood = null;
    }
    public static void tick() {
        if (!ON) return;
        Minecraft mc = Minecraft.getInstance();
        long now = System.nanoTime();
        fuses.removeIf(f -> { if (now < f.until) return false; f.of.waits = false; f.of.note += ". No explosion"; changed(); return true; });
        if (dirty && now > save) { dirty = false; Kept k = copy(); Thread t = new Thread(() -> write(text(k)), "NorthstarClient practice"); t.setDaemon(true); t.start(); }
        LocalPlayer p = mc.player;
        if (p == null) { forget(); return; }
        slot(p);
        boolean down = p.fallDistance > 0 && !p.onGround();
        if (down && !falling) fell = now;
        if (falling && p.onGround()) landed = now;
        falling = down;
        if (gliding && !p.isFallFlying()) glided = p.onGround() ? 0 : now;
        gliding = p.isFallFlying();
        boolean full = p.getAttackStrengthScale(0) >= 1;
        if (full && !wasReady) ready = now;
        wasReady = full;
        if (!p.isUsingItem() || !p.getUseItem().is(Items.BOW)) drawn = 0; else if (drawn == 0 && p.getTicksUsingItem() >= 20) drawn = now;
        if (p.hurtTime > hurt) ended("You took damage");
        hurt = p.hurtTime;
        if (chain > 0 && !within(chained, now, 3000)) ended("No hit for 3 s");
        heals.removeIf(h -> {
            float got = p.getHealth() - h.had;
            if (got < 1.5f && now < h.until) return false;
            h.of.waits = false;
            h.of.ok = got >= 1.5f;
            h.of.note += h.of.ok ? String.format(Locale.ROOT, ", healed %.1f hearts", got / 2) : ", no health back";
            for (Card c : cards) if (c.of == h.of) c.since = now;
            if (h.of.ok) count(h.of); else changed();
            return true;
        });
        // Water under the feet, or the ground. Some versions notice the water a tick after the landing.
        if (clutch != 0) {
            if (touched == 0 && (p.isInWater() || p.onGround())) touched = now;
            if (p.isInWater() || within(touched, now, 10_000) && now - touched > 120 * MS) {
                add(done(Move.CLUTCH, ms(clutch, touched), p.isInWater(), String.format(Locale.ROOT, p.isInWater() ? "Fell %.1f blocks" : "Fell %.1f blocks, missed the water", height)));
                clutch = 0;
            } else if (!within(clutch, now, 3000)) clutch = 0;
        }
        if (popped != 0) refill(p, now);
        // An ender pearl moves the player at once, further than anybody runs in a tick.
        Vec3 here = p.position();
        if (pearl != 0 && stood != null && !p.isFallFlying() && here.distanceTo(stood) > 3) { arrived = now; pearl = 0; }
        if (!within(pearl, now, 10_000)) pearl = 0;
        stood = here;
        while (KEY.consumeClick()) if (mc.gui.screen() == null) mc.gui.setScreen(new PracticeScreen(null));
    }
    /** After a pop: the hands are empty once the server has said so, and then hold a totem again. */
    private static void refill(LocalPlayer p, long now) {
        boolean has = totem(p.getMainHandItem()) || totem(p.getOffhandItem()), more = has;
        for (int i = 0; i < p.getInventory().getContainerSize() && !more; i++) more = totem(p.getInventory().getItem(i));
        if (p.isDeadOrDying()) popped = 0;
        else if (!has) {
            emptied = true;
            if (within(popped, now, 8000)) return;
            if (more) add(done(Move.TOTEM, -1, false, "Not in your hand after 8 s"));
            popped = 0;
        } else if (emptied) {
            add(done(Move.TOTEM, ms(popped, Math.max(popped, when(any))), true, totem(p.getOffhandItem()) ? "In your off hand" : "In your main hand"));
            popped = 0;
        } else if (!within(popped, now, 500)) popped = 0; // The other hand had one.
    }
    // ---- results ----
    private static void add(Try t) {
        List<Try> l = LOGS[t.move.ordinal()].tries;
        l.add(t);
        if (l.size() > KEEP) l.remove(0);
        if (!t.move.quiet()) {
            latest = t.move;
            cards.addFirst(new Card(t, System.nanoTime()));
            while (cards.size() > CARDS) cards.removeLast();
        }
        if (t.ok) count(t); else changed();
    }
    /** Only what worked can be a best time. */
    private static void count(Try t) {
        Log l = LOGS[t.move.ordinal()];
        int n = 0, sum = 0;
        for (int i = l.tries.size() - 1; i >= 0 && n < 10; i--) { Try o = l.tries.get(i); if (o != t && o.ok) { sum += o.ms; n++; } }
        if (n >= 3 && !t.move.hits()) { int d = t.ms - Math.round(sum / (float) n); t.against = (d > 0 ? "+" : "") + d; }
        if (l.best < 0 || (t.move.hits() ? t.ms > l.best : t.ms < l.best)) { t.best = l.best >= 0; l.best = t.ms; } changed(); }
    private static void changed() { version++; if (!dirty) { dirty = true; save = System.nanoTime() + 5000 * MS; } }
    static List<Try> tries(Move m) { return LOGS[m.ordinal()].tries; }
    static int best(Move m) { return LOGS[m.ordinal()].best; }
    static void clear(Move m) { LOGS[m.ordinal()] = new Log(); fuses.clear(); heals.clear(); cards.clear(); changed(); }
    static void next() { place = (place + 1) % PLACES.length; changed(); }

    // ---- file ----
    private static Path file() { return FabricLoader.getInstance().getGameDir().resolve("northstar").resolve("practice.json"); }
    /** The lists as they are now, so that the text can be made beside the game without holding it up. */
    private record Kept(int place, int[] best, List<List<Try>> tries) { }
    private static Kept copy() { int[] b = new int[LOGS.length]; List<List<Try>> l = new ArrayList<>(); for (int i = 0; i < LOGS.length; i++) { b[i] = LOGS[i].best; l.add(new ArrayList<>(LOGS[i].tries)); } return new Kept(place, b, l); }
    private static String text(Kept k) {
        JsonObject all = new JsonObject(), moves = new JsonObject();
        all.addProperty("format", 1);
        all.addProperty("place", k.place);
        for (Move m : Move.values()) {
            JsonObject o = new JsonObject();
            JsonArray list = new JsonArray();
            for (Try t : k.tries.get(m.ordinal())) { JsonArray a = new JsonArray(); a.add(t.at); a.add(t.ms); a.add(t.ok); a.add(t.note); list.add(a); }
            o.addProperty("best", k.best[m.ordinal()]);
            o.add("tries", list);
            moves.add(m.name().toLowerCase(Locale.ROOT), o);
        }        all.add("moves", moves);
        return all.toString();
    }
    private static synchronized void write(String s) {
        try {
            Path f = file(), n = f.resolveSibling("practice.new");
            Files.createDirectories(f.getParent());
            Files.writeString(n, s);
            Files.move(n, f, StandardCopyOption.REPLACE_EXISTING);
        } catch (IOException e) { LoggerFactory.getLogger("NorthstarClient").warn("The practice times could not be saved", e); }
    }
    private static void read() {
        if (!Files.exists(file())) return;
        try {
            JsonObject all = JsonParser.parseString(Files.readString(file())).getAsJsonObject();
            place = Math.floorMod(all.get("place").getAsInt(), PLACES.length);
            for (Move m : Move.values()) {
                JsonObject o = all.getAsJsonObject("moves").getAsJsonObject(m.name().toLowerCase(Locale.ROOT));
                if (o == null) continue;
                LOGS[m.ordinal()].best = o.get("best").getAsInt();
                for (JsonElement e : o.getAsJsonArray("tries")) { JsonArray a = e.getAsJsonArray(); tries(m).add(new Try(m, a.get(0).getAsLong(), a.get(1).getAsInt(), a.get(2).getAsBoolean(), a.get(3).getAsString())); }
            }
        } catch (IOException | RuntimeException e) {
            // Kept beside the new one, in case somebody wants to repair it.
            try { Files.move(file(), file().resolveSibling("practice.broken"), StandardCopyOption.REPLACE_EXISTING); } catch (IOException ignored) { }
            LoggerFactory.getLogger("NorthstarClient").warn("The practice times could not be read, so they start anew", e);
        }
    }

    // ---- on the screen while playing ----
    private static int faded(int color, double k) { return (int) ((color >>> 24) * k) << 24 | color & 0xFFFFFF; }
    /** The last tries, for a few seconds each. */
    public static void draw(GuiGraphicsExtractor g) {
        if (!ON || cards.isEmpty()) return;
        long now = System.nanoTime();
        cards.removeIf(c -> now - c.since > SHOWN);
        Minecraft mc = Minecraft.getInstance();
        if (place == 4 || mc.gui.screen() instanceof PracticeScreen) return;
        Font f = mc.font;
        int w = mc.getWindow().getGuiScaledWidth(), h = mc.getWindow().getGuiScaledHeight();
        // As wide as the longest line, all of them alike.
        int wide = WIDE;
        for (Card c : cards) wide = Math.min(Math.min(MOST, w / 3), Math.max(wide, f.width(line(c.of)) + (c.of.against.isEmpty() ? 14 : 24 + f.width(c.of.against))));
        int x = place % 2 == 0 ? 6 : w - wide - 6, y = place < 2 ? h / 2 - 50 : 6;
        for (Card c : cards) {
            double k = Math.min(1, (SHOWN - (now - c.since)) / (double) FADE);
            if (k > 0.05) card(g, f, c.of, x, y, wide, k);
            y += HIGH + 3;
        }
    }
    private static String line(Try t) { return t.best ? t.move.hits() ? "New best combo" : "New best time" : t.note.endsWith("No explosion") ? "No explosion" : t.note; }
    private static void card(GuiGraphicsExtractor g, Font f, Try t, int x, int y, int wide, double k) {
        int mark = t.best ? Rows.STAR : t.ok ? Rows.GOOD : t.waits ? Rows.DIM : Rows.BAD;
        Night.box(g, x, y, wide, HIGH, faded(0xD8101733, k), faded(0xD833406E, k));
        g.fill(x, y + 1, x + 2, y + HIGH - 1, faded(mark, k));
        String v = t.value();
        int right = x + wide - 6 - f.width(v);
        g.text(f, v, right, y + 5, faded(t.best ? Rows.STAR : t.ok || t.waits ? Rows.TEXT : Rows.BAD, k), false);
        g.text(f, Rows.fit(f, t.move.title, right - x - 12), x + 8, y + 5, faded(Rows.TEXT, k), false);
        // Below the time, how far it is from the average.
        int more = t.against.isEmpty() ? 0 : f.width(t.against) + 10;
        if (more > 0) g.text(f, t.against, x + wide - 6 - f.width(t.against), y + 15, faded(t.against.startsWith("-") ? Rows.GOOD : t.against.equals("0") ? Rows.DIM : 0xFFE9B08A, k), false);
        g.text(f, Rows.fit(f, line(t), wide - 14 - more), x + 8, y + 15, faded(t.best ? Rows.STAR : Rows.SOFT, k), false);
    }
}

package dev.northstar.companion;

import net.caffeinemc.mods.sodium.api.config.ConfigEntryPoint;
import net.caffeinemc.mods.sodium.api.config.structure.BooleanOptionBuilder;
import net.caffeinemc.mods.sodium.api.config.structure.ConfigBuilder;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;

/** The same two switches on Sodium's own video settings page. Sodium calls this through the interface it has for other mods; without Sodium nobody does. */
public final class VideoPage implements ConfigEntryPoint {
    private static final Identifier STARS = id("see_the_stars"), LAND = id("keep_visited_land");
    private static Identifier id(String name) { return Identifier.fromNamespaceAndPath("northstar_companion", name); }

    @Override public void registerConfigLate(ConfigBuilder b) {
        BooleanOptionBuilder stars = b.createBooleanOption(STARS).setName(Component.literal(Stars.NAME)).setTooltip(Component.literal(Stars.about()))
            .setStorageHandler(() -> { }).setDefaultValue(false).setBinding(v -> Stars.set(v, null), Stars::on);
        BooleanOptionBuilder land = b.createBooleanOption(LAND).setName(Component.literal(Land.NAME)).setTooltip(Component.literal(Land.about()))
            .setStorageHandler(() -> { }).setDefaultValue(false).setBinding(v -> Land.set(v, null), Land::on)
            .setEnabledProvider(s -> s.readBooleanOption(STARS), STARS);
        b.registerOwnModOptions().setName("NorthstarClient").addPage(b.createOptionPage().setName(Component.literal("View")).addOptionGroup(b.createOptionGroup().addOption(stars).addOption(land)));
    }
}
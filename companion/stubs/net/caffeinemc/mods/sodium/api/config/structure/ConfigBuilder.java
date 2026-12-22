// Compiled against, never shipped: the part of Sodium's public interface for other mods that VideoPage uses.
package net.caffeinemc.mods.sodium.api.config.structure;

public interface ConfigBuilder {
    ModOptionsBuilder registerOwnModOptions();
    OptionPageBuilder createOptionPage();
    OptionGroupBuilder createOptionGroup();
    BooleanOptionBuilder createBooleanOption(net.minecraft.resources.Identifier id);
}

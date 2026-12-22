// Compiled against, never shipped: the part of Sodium's public interface for other mods that VideoPage uses.
package net.caffeinemc.mods.sodium.api.config.structure;

public interface OptionPageBuilder extends PageBuilder {
    OptionPageBuilder setName(net.minecraft.network.chat.Component name);
    OptionPageBuilder addOptionGroup(OptionGroupBuilder group);
}

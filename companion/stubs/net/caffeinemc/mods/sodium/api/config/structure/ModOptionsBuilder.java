// Compiled against, never shipped: the part of Sodium's public interface for other mods that VideoPage uses.
package net.caffeinemc.mods.sodium.api.config.structure;

public interface ModOptionsBuilder {
    ModOptionsBuilder setName(String name);
    ModOptionsBuilder addPage(PageBuilder page);
}

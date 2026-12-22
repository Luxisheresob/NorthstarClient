// Compiled against, never shipped: the part of Sodium's public interface for other mods that VideoPage uses.
package net.caffeinemc.mods.sodium.api.config.structure;

import java.util.function.Consumer;
import java.util.function.Function;
import java.util.function.Supplier;
import net.caffeinemc.mods.sodium.api.config.ConfigState;
import net.caffeinemc.mods.sodium.api.config.StorageEventHandler;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;

public interface BooleanOptionBuilder extends OptionBuilder {
    BooleanOptionBuilder setName(Component name);
    BooleanOptionBuilder setTooltip(Component text);
    BooleanOptionBuilder setStorageHandler(StorageEventHandler handler);
    BooleanOptionBuilder setDefaultValue(Boolean value);
    BooleanOptionBuilder setBinding(Consumer<Boolean> save, Supplier<Boolean> load);
    BooleanOptionBuilder setEnabledProvider(Function<ConfigState, Boolean> provider, Identifier... needs);
}
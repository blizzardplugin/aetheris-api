<?php
namespace Example;
use pocketmine\plugin\PluginBase;
use pocketmine\command\Command;
use pocketmine\command\CommandSender;

class HelloBR extends PluginBase {
    public function onEnable() {
        $this->getLogger()->info("HelloBR carregado.");
    }
    public function onCommand(CommandSender $sender, Command $command, $label, array $args) {
        switch (strtolower($command->getName())) {
            case "ola":
                $sender->sendMessage("Olá, Brasil!");
                return true;
            case "regras":
                $sender->sendMessage("Respeite os demais jogadores.");
                return true;
        }
        return false;
    }
    public function onDisable() {
        $this->getLogger()->info("HelloBR desativado.");
    }
}

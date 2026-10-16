<?php
namespace Complex;
use pocketmine\plugin\PluginBase;
use pocketmine\event\Listener;
use pocketmine\event\block\BlockPlaceEvent;
use pocketmine\event\block\BlockBreakEvent;
use pocketmine\event\player\PlayerChatEvent;
use pocketmine\command\Command;
use pocketmine\command\CommandSender;
class GuardBR extends PluginBase implements Listener {
    private $visits = 0;
    public function onEnable() {
        $this->getServer()->getPluginManager()->registerEvents($this, $this);
        $this->getServer()->getScheduler()->scheduleRepeatingTask(new Pulse($this), 20);
        $this->getLogger()->info("GuardBR ativo");
    }
    public function onCommand(CommandSender $sender, Command $command, $label, array $args) {
        $this->visits++;
        if (count($args) > 0) {
            $sender->sendMessage(Formatter::prefix() . $args[0] . " #" . $this->visits);
        } else {
            $sender->sendMessage("Visitas " . $this->visits);
        }
        $this->getServer()->dispatchCommand($sender, "status");
        return true;
    }
    /** @priority HIGH
     * @ignoreCancelled true
     */
    public function onPlace(BlockPlaceEvent $event) {
        if ($event->getBlock()->getId() === $this->getConfig()->get("protected", 7)) {
            $event->setCancelled(true);
        }
    }
    public function onBreak(BlockBreakEvent $event) {
        if ($event->getBlock()->getId() === 1) {
            $this->getLogger()->info("Quebra " . $event->getPlayer()->getName());
            $event->setCancelled(true);
        }
    }
    public function onChat(PlayerChatEvent $event) {
        if ($event->getMessage() === "bloquear") {
            $event->setCancelled(true);
        }
    }
    public function pulse() {
        $this->visits++;
        $this->getLogger()->info("Pulso " . $this->visits);
    }
}

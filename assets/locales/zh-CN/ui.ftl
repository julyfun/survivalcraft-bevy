# 占位变量必须与 en-US 一致；语序、复数和换行由译文决定。
ui-inventory-title = 背包
ui-crafting-hand = 随身合成
ui-crafting-table = 合成
ui-furnace-title = 熔炉
ui-furnace-batch = 原料
ui-furnace-fuel = 燃料
ui-inventory-split = 拆分
ui-menu-play = 游玩
ui-menu-content = 内容
ui-menu-settings = 设置
ui-menu-help = 帮助
ui-language-name = 简体中文
ui-sound-on = 开启
ui-sound-off = 关闭
ui-empty-hand = 空手
ui-health-food-held = 生命 { $health }%   饱食 { $food }%   |   { $held }
ui-held-count = { $item } ×{ $count }
ui-settings =
    鼠标灵敏度 { $sensitivity }   [ - / = ]
    声音 { $sound }   [ M ]
    语言：{ $language }   [ L ]
ui-setting-performance = 性能显示：{ $state }   [ P ]
ui-settings-back = 返回   [ Esc ]
ui-setting-starter-chests = 调试模式（下次进入世界生效）：{ $state }   [ B ]
ui-debug-title = 调试模式
ui-debug-level = 等级：{ $level }
ui-debug-supplies = 在身边生成一组分类物资箱
ui-debug-level-up = + 提升一级
ui-debug-level-down = − 降低一级
ui-debug-close = 返回游戏（F3 / Esc）
ui-content-count = { $blocks } 种方块定义  /  { $recipes } 个内置配方
ui-controls-help =
    WASD 移动   /   鼠标转向   /   空格跳跃或游泳   /   Shift 切换潜行
    左键挖掘   /   右键放置   /   1-9 / 0 选择   /   E 背包与合成   /   C 衣物   /   F 创造飞行   /   Esc 暂停
    G 编辑物品/方块   /   拖动弩弦上弦
ui-item-count = { $count } 个物品
ui-chest-title = 箱子
ui-body-food-title = 身体/食物
ui-food-too-sick = 你病得太重，吃不下这个
ui-food-full = 你已经吃饱了，不能再吃了！
ui-food-very-risky = 味道糟透了，别再吃了！
ui-food-risky = 味道不对劲，别再吃了
ui-food-over-satiated = 换点别的吃，再吃就要生病了！
ui-food-repeated = 你吃这种食物太频繁了
ui-food-well-fed = 你已经吃得很饱了
ui-food-good = 味道不错，但还想再吃点
ui-food-nausea = 你感到恶心
ui-death-respawn = 点击重生
ui-death-restart = 点击重新开始冒险
ui-death-cruel = 残酷模式无法重生
ui-death-message =
    你已死亡

    死亡原因：{ $cause }

    { $action }

# World browser / lifecycle. Seeds and names remain untranslated save data.
ui-world-leave = 退出
ui-world-back = <
ui-world-title = 已有世界
ui-world-new-title = 创建新世界
ui-world-loading = 正在读取或保存世界……
ui-world-empty = 还没有世界，创建一个新世界开始吧。
ui-world-damaged = 无法读取此存档
ui-world-details = { $size } · { $saved } · { $players } 位玩家 · { $mode }
ui-world-play = 开始！
ui-world-new = 新建世界
ui-server-join = 加入服务器
ui-server-description = 直接进入该服务器正在运行的世界。
ui-server-address = 服务器 IP:端口：
ui-server-player = 角色名：
ui-server-connect = 连接
ui-server-cancel = 取消
ui-server-connecting = 正在连接……
ui-server-invalid-address = 请输入 IP 地址和端口，例如 127.0.0.1:40100。
ui-server-invalid-player = 请输入 1～32 个字符的角色名。
ui-server-failed = 连接失败
ui-server-incompatible = 客户端与服务器版本不同，请更新两端。
ui-server-credential-error = 此服务器已不再识别该角色的凭据。
ui-server-already-connected = 此角色已经在线，请换一个角色名。
ui-server-full = 服务器人数已满。
ui-server-timeout = 服务器未能完成连接，请重试。
ui-server-reconnecting = 连接中断，正在重连…
ui-world-create = 创建世界
ui-world-name = 世界名称：
ui-world-seed = 世界种子：
ui-world-seed-hint = 留空以使用随机种子
ui-world-mode = 游戏模式：
ui-world-invalid-name = 世界名称无效：使用 1～14 个英文字母、数字或空格，首尾须为字母或数字。
ui-mode-creative = 创造
ui-mode-creative-description = 所有物品无限供应，挖掘瞬间完成，可以飞行且不会死亡，适合自由建造。
ui-mode-harmless = 无害
ui-mode-harmless-description = 较容易的生存模式。动物不会主动攻击，坠落伤害更低，生命恢复很快，挖掘快 25%。
ui-mode-survival = 生存
ui-mode-survival-description = 默认生存模式。世界充满危险，死亡后可在最近的睡眠位置复活。
ui-mode-challenging = 挑战
ui-mode-challenging-description = 进阶生存模式。危险动物更多，温度、饥饿和生命模拟更加严苛，不能在空中放置方块。
ui-mode-cruel = 残酷
ui-mode-cruel-description = 规则与挑战模式相同，但死亡后无法复活。选择残酷模式后不能再切换模式。
ui-mode-adventure = 冒险
ui-mode-adventure-description = 用于制作和分享冒险地图。没有工具不能挖掘，生命不会自动恢复。先在创造模式制作地图，再切换为冒险模式。

# Offline world properties.
ui-world-properties = ...
ui-world-properties-title = 世界属性
ui-world-apply = 应用修改
ui-world-discard-title = 放弃修改？
ui-world-discard-message = 世界属性已修改，但尚未应用。
ui-world-discard = 是
ui-world-keep = 否

ui-sleep-dry-land = 你必须站在干燥的陆地上
ui-sleep-uncomfortable = 这里太不舒服，无法入睡
ui-sleep-not-tired = 你还不够疲倦
ui-sleep-too-wet = 你身上太湿了
ui-sleep-shelter = 你需要更好的庇护所
ui-sleep-faint = 你快要昏倒了，快去睡觉！
ui-sleep-falling = 你快站不稳了，去睡觉吧
ui-sleep-very-tired = 你非常疲倦，去睡觉吧
ui-sleep-tired = 你累了，打个盹吧
ui-sleep-exhausted = 再也走不动了
ui-sleep-wet-wake = 嘶，好湿！
ui-sleep-early-wake = 嗯……现在几点了？
ui-sleep-zzz = 呼……
ui-sleep-aaa = 啊……
ui-sleep-wake-prompt = 按键或点击以提前醒来
ui-sleep-unconscious = 你因缺乏睡眠而昏倒了
ui-weapon-bow-title = 弓
ui-weapon-crossbow-title = 弩
ui-weapon-musket-title = 火枪
ui-weapon-load-arrow = 装填箭矢
ui-weapon-pull = 拉弦
ui-weapon-load-bolt = 装填弩箭
ui-weapon-load-powder = 装填火药
ui-weapon-load-wad = 装填棉塞
ui-weapon-load-bullet = 装填弹丸
ui-weapon-ready = 可以发射
ui-shot-load-arrow = 请先装入箭
ui-shot-draw-crossbow = 请先拉开弩弦
ui-shot-load-bolt = 请先装入弩箭
ui-shot-load-powder = 请先装入火药
ui-shot-blind = 未装弹丸，已空放
ui-shot-pvp-disabled = 已禁用玩家之间的攻击
ui-shot-requires-level = 使用{ $item }需要达到{ $level }级

ui-voltage-title = 调整电压
ui-voltage-value = { $volts }V（{ $state }）
ui-voltage-low = 低
ui-voltage-high = 高
ui-voltage-ok = 确定
ui-voltage-cancel = 取消
ui-voltage-changed = 物品或方块已改变，请重新打开编辑界面。
ui-voltage-reach = 请靠近并直接看向方块。
ui-voltage-invalid = 无法编辑此电压或物品。

ui-delay-title = 调整延时
ui-delay-value = { $seconds } 秒
ui-delay-invalid = 无法编辑此延时或物品。

ui-too-many-creatures = 生物数量过多

ui-time-button = 时间 [T]
ui-time-pointer-hint = 按住 Alt 可用鼠标点击
ui-time-dawn = 黎明
ui-time-noon = 正午
ui-time-dusk = 黄昏
ui-time-midnight = 午夜

ui-menu-paused = 已暂停
ui-pause-days = 世界生存天数：{ $days } 天
ui-menu-resume = 继续游戏
ui-home-credit = 原作：Candy Rufus Games
ui-world-scanning = 正在扫描存档……

ui-world-summary = { $count } 个世界 · { $size }

ui-world-none = 没有存档
ui-world-delete = 删除
ui-world-delete-title = 删除世界
ui-world-delete-message = 确定要删除“{ $name }”吗？这个世界将被永久删除。
ui-world-delete-yes = 是
ui-world-delete-no = 否
ui-world-options = 更改世界选项：
ui-world-options-open = 选项……
ui-world-options-title = 更改世界选项
ui-option-respawn = 冒险模式复活：
ui-option-mechanics = 冒险模式生存机制：
ui-option-friendly-fire = 玩家互相攻击：
ui-option-allowed = 允许
ui-option-not-allowed = 不允许
ui-option-disallowed = 禁止
ui-option-enabled = 开启
ui-option-disabled = 关闭
ui-option-respawn-description = 允许冒险模式死亡后复活；不允许时，死亡会重新开始冒险世界。
ui-option-mechanics-description = 决定冒险模式是否启用生存机制，例如饥饿、疲劳和体温。
ui-option-friendly-fire-description = 决定玩家能否攻击并伤害其他玩家。
ui-inventory-entry = 合成 (E)
    按住 Alt 点击
ui-self-view-entry = 装备 (C)
ui-action-entry = 操作
ui-action-load = 上膛（G）
ui-action-sneak = 潜行 (Shift)
ui-hud-level = 等级 { $level }

ui-server-setup-title = 创建服务器世界
ui-server-setup-waiting = 等待创建服务器世界
ui-server-setup-creating = 正在创建服务器世界……
ui-server-setup-hint = 世界准备好后将自动进入；返回可断开连接。
ui-server-setup-not-owner = 另一位玩家正在配置世界，请等待。
ui-server-setup-disconnected = 服务器连接已断开，请重新连接。
ui-server-setup-failed = 世界创建失败，请检查设置或服务器日志后重试。

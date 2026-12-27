//! Only System Config text passes through here. Pack names, paths and the
//! cartridge's dialogue belong to the user or game.
use mido::i18n;

const LANGUAGES: [(&str, &str); 3] = [("en", "English"), ("ja", "日本語"), ("zh", "简体中文")];

pub(super) struct Language {
    index: usize,
    catalog: i18n::Catalog,
}

impl Language {
    pub fn new(code: &str) -> Self {
        let index = LANGUAGES.iter().position(|(k, _)| *k == code).unwrap_or(0);
        let labels = LOCAL
            .iter()
            .filter_map(|(en, ja, zh)| {
                let translated = match index {
                    1 => ja,
                    2 => zh,
                    _ => return None,
                };
                Some((en.to_string(), translated.to_string()))
            })
            .collect();
        Self {
            index,
            catalog: i18n::Catalog::new(LANGUAGES[index].0, labels),
        }
    }
    pub fn label(&self) -> &'static str {
        LANGUAGES[self.index].1
    }
    pub fn step(&self, by: i32) -> &'static str {
        LANGUAGES[(self.index as i32 + by).rem_euclid(LANGUAGES.len() as i32) as usize].0
    }
    pub fn text(&self, s: &str) -> String {
        // Context matters. For example Mido's ACTIVE describes a quest.
        let key = match s {
            "Resume" | "Volume" | "Windowed" | "Fullscreen" | "Cancel" | "Update" | "Enabled"
            | "On" | "Off" => i18n::binding(s),
            _ => s,
        };
        self.catalog.get(key).into_owned()
    }
    pub fn path(&self, s: &str) -> String {
        if s.starts_with('\x1f') {
            self.catalog.get(s).into_owned()
        } else {
            s.to_owned()
        }
    }
    pub fn status(&self, campaign: &str, art: &str) -> String {
        format!(
            "{}   /   {}",
            self.text(campaign),
            self.text("{} art").replace("{}", art)
        )
    }
}

// Shared actions, texture categories and file selection come from Mido.
#[rustfmt::skip]
pub(super) const LOCAL: &[(&str, &str, &str)] = &[
    ("Game text", "ゲーム内テキスト", "游戏文本"),
    ("Original English", "原作の英語", "原版英文"),
    ("Auto follows the first enabled translation in the load order.", "自動では読み込み順で最初の有効な翻訳を使います。", "自动模式按加载顺序使用第一个已启用的翻译语言。"),
    ("Choose a translation or the original English text. Apply to restart.", "翻訳または原作の英語を選び、適用して再起動してください。", "选择译文或原版英文，应用并重启后生效。"),
    ("Game text changed on disk. Reopen the game first.", "ゲーム内テキストの設定が変更されました。ゲームを開き直してください。", "游戏文本设置已在外部更改，请重新启动游戏。"),
    ("Install translation and file mods, change load order or remove packages.", "翻訳やファイル MOD を追加、並べ替え、削除します。", "安装翻译和文件模组、调整加载顺序或卸载。"),
    ("Launch normally to manage file mods.", "通常起動時に MOD を管理できます。", "请在正常启动时管理模组。"),
    ("Apply or discard pending mod edits before importing textures.", "テクスチャの読み込み前に MOD の変更を適用または破棄してください。", "请先应用或放弃待处理的模组修改，再导入贴图。"),
    ("Choose a mod ZIP, texture ZIP or texture folder.", "MOD の ZIP、テクスチャの ZIP またはフォルダーを選んでください。", "请选择模组 ZIP、贴图 ZIP 或贴图文件夹。"),
    ("Enable one game language at a time.", "有効にできるゲーム言語は 1 つです。", "一次只能启用一种游戏语言。"),
    ("Restart or quit", "再起動・終了", "重启或退出"),
    ("Restart to apply settings or quit the game. Save your progress first.", "設定を適用して再起動するか、ゲームを終了します。先にセーブしてください。", "重启以应用设置，或退出游戏。请先保存进度。"),
    ("Controls & fast-forward", "キー設定と早送り", "按键与加速"),
    ("Remap controls or scroll to Fast-forward to change speed and activation.", "キー設定の下部で早送りの速度と操作方法を変更できます。", "可更改游戏按键，或在列表下方设置加速倍率和触发方式。"),
    ("Confirm again to reset keyboard and controller. Back cancels.", "もう一度決定でキーボードとコントローラーを初期化します。戻ると取り消します。", "再次确认将重置键盘和手柄。返回可取消。"),
    ("Press a key. Esc or R3 cancels. Stick and trigger controls stay fixed.", "キーを押してください。Esc または R3 で取消。スティックとトリガーは固定です。", "请按下键盘按键，按 Esc 或 R3 取消。摇杆和扳机功能固定。"),
    ("Press a key or a controller button. Esc or R3 cancels.", "キーかボタンを押してください。Esc または R3 で取り消します。", "请按下键盘或手柄按键，按 Esc 或 R3 取消。"),
    ("Change the shortcut. Pushing the right stick up also activates fast-forward.", "早送りのキーを変更します。右スティックを上に倒しても早送りできます。", "更改加速快捷键。向上推右摇杆也能加速。"),
    ("Fast-forward speeds up gameplay and audio. Opening settings restores normal speed.", "早送り中は音声も速くなります。設定画面を開くと通常の速度に戻ります。", "加速时声音也会加快。打开系统设置会恢复正常速度。"),
    ("Hold to speed up, or choose Toggle and press again to stop.", "押している間だけ早送りするか、押すたびに切り替えるかを選びます。", "按住时持续加速，或选择按一次切换，再按一次恢复正常速度。"),
    ("Restore the default controls for both devices.", "キーボードとコントローラーの割り当てを初期化します。", "恢复键盘和手柄的默认按键。"),
    ("Change the keyboard shortcut. Stick and trigger controls stay fixed.", "キーを変更します。スティックとトリガーは固定です。", "更改键盘快捷键。摇杆和扳机功能固定。"),
    ("Select an action, then press a key or button. Assigned controls swap places.", "項目を選んでキーかボタンを押します。使用中の場合は割り当てを交換します。", "选中操作后按下键盘或手柄按键。若该键已被使用，两项按键会互换。"),
    ("Back up or restore the current campaign without changing the other one.", "プレイ中のモードのセーブデータだけをバックアップ、復元します。", "仅备份或恢复当前模式的存档，两种模式互不影响。"),
    ("Copy saved progress only. Save in the game first.", "保存済みのデータだけをコピーします。先にゲーム内でセーブしてください。", "仅备份已保存的进度。请先在游戏中存档。"),
    ("Open backups outside a replay or recording.", "録画やリプレイを終了してから開いてください。", "请在结束录制或回放后再打开存档备份。"),
    ("Resume until saving or loading finishes.", "ゲームを再開してセーブやロードが終わるまでお待ちください。", "请先返回游戏，等存读档结束。"),
    ("1 slot", "1 件", "1 个存档"),
    ("{} slots", "{} 件", "{} 个存档"),
    ("Unavailable", "使用不可", "不可用"),
    ("Cannot use this backup. Check its files and game mode.", "バックアップのファイルとゲームモードを確認してください。", "备份不可用。请检查文件和游戏模式。"),
    ("Select a date to see all slots. The longest play time is shown here.", "最長のプレイ時間を表示しています。日時を選ぶと全スロットを確認できます。", "此处显示游戏时长最久的存档。选择日期可查看所有槽位。"),
    ("Restoring replaces every slot, including the field save.", "フィールドセーブを含め、すべてのスロットが置き換わります。", "恢复时将替换所有槽位，包括野外存档。"),
    ("Restore all slots…", "全スロットを復元…", "恢复全部存档…"),
    ("Field Save", "フィールドセーブ", "野外存档"),
    ("File {}", "ファイル {}", "存档 {}"),
    ("SYSTEM CONFIG", "システム設定", "系统设置"),
    ("{} art", "{} のイラスト", "{} 美术"),
    ("Classic preview", "Classic プレビュー", "Classic 预览"),
    ("Campaign", "ゲームモード", "游戏模式"),
    ("Artwork", "イラスト", "美术"),
    ("Battle EXP", "戦闘の経験値", "战斗经验"),
    ("Battle Macca", "戦闘のマッカ", "战斗魔货"),
    ("Choose save folder", "セーブフォルダーを選択", "选择存档目录"),
    ("Replace all Classic slots?", "Classic の全データを置き換えますか？", "要替换全部 Classic 存档吗？"),
    ("Choose a Demonica user folder or a Citra or Azahar sdmc folder.", "Demonica の user または Citra・Azahar の sdmc を選んでください。", "选择 Demonica 的 user 目录，或 Citra、Azahar 的 sdmc 目录。"),
    ("Choose the Classic user folder with its original campaign marker.", "モード識別ファイルが残っている Classic の user を選んでください。", "选择保留有原始模式标记的 Classic 存档目录 user。"),
    ("No Classic saves found.", "Classic のセーブがありません。", "未找到 Classic 存档。"),
    ("Cannot read this profile. Close the other game and choose a different folder for the same campaign.", "読み込めません。別のゲームを終了し、同じモードの別のフォルダーを選んでください。", "无法读取。请关闭另一份游戏，并选择同模式的其他存档目录。"),
    ("This replaces all Classic slots, including the field save. Redux saves stay separate.", "フィールドを含む Classic の全セーブが置き換わります。Redux には影響しません。", "导入会替换全部 Classic 存档，包括野外存档。Redux 存档不受影响。"),
    ("Replace all Redux slots?", "Redux の全データを置き換えますか？", "要替换全部 Redux 存档吗？"),
    ("This replaces all Redux slots, including the field save. Classic saves stay separate.", "フィールドを含む Redux の全セーブが置き換わります。Classic には影響しません。", "导入会替换全部 Redux 存档，包括野外存档。Classic 存档不受影响。"),
    ("Close the other game first. Preview saves from another installation before importing.", "もう一方のゲームを終了してから、取り込むセーブを確認してください。", "请先关闭另一份游戏，再预览要导入的存档。"),
    ("Dungeon view", "ダンジョン表示", "迷宫视野"),
    ("Fit window", "画面に合わせる", "适应窗口"),
    ("Original 5:3", "標準 5:3", "原版 5:3"),
    ("Fit the dungeon to the window in immersive mode. Battles and menus stay at 5:3.", "没入モードの移動中は画面に合わせて表示します。戦闘とメニューは 5:3 のままです。", "沉浸模式下行走时按窗口大小扩展视野。战斗和菜单保持原版 5:3 比例。"),
    ("Minimap", "ミニマップ", "小地图"),
    ("Nearby", "周辺", "附近"),
    ("Overview", "広域", "全览"),
    ("Choose the walking view in immersive mode. You can still open the full map.", "没入モードの移動中の表示を変更します。非表示でも全体マップを開けます。", "设置沉浸模式下行走时的小地图范围。关闭后仍可打开完整地图。"),
    ("Frame interpolation requires shared Vulkan.", "フレーム補間には Vulkan のデバイス共有が必要です。", "补帧需要共享 Vulkan 设备。"),
    ("Smooth camera, battle and menu motion. Uses more GPU power.", "カメラや戦闘、メニューの動きを滑らかにします。GPU の負荷が上がります。", "让镜头、战斗和菜单动画更流畅。会增加显卡负载。"),
    ("English font", "英語フォント", "英文字体"),
    ("Game or pack", "標準またはパック", "原版或贴图包"),
    ("HD", "高精細", "高清"),
    ("HD overrides matching font textures. Use Vulkan and 2× resolution or higher.", "パックより高精細フォントが優先されます。Vulkan が必要です。解像度は 2× 以上を推奨します。", "高清字体优先于贴图包内的同款字体。需要 Vulkan，建议使用 2× 或更高分辨率。"),
    ("HD text needs Vulkan.", "高精細フォントには Vulkan が必要です。", "高清字体需要 Vulkan。"),
    ("Internal resolution", "内部解像度", "内部分辨率"),
    ("Window mode", "画面モード", "显示模式"),
    ("Automatic", "自動", "自动"),
    ("Menu language", "メニュー言語", "菜单语言"),
    ("Texture packs", "テクスチャパック", "贴图包"),
    ("Original DS game", "DS 版のゲーム", "DS 版游戏"),
    ("Not selected", "未選択", "未选择"),
    ("Verified", "確認済み", "已验证"),
    ("Active", "使用中", "生效中"),
    ("Paused", "一時停止中", "已暂停"),
    ("Inactive", "未使用", "未生效"),
    ("Filtered", "全項目オフ", "全部关闭"),
    ("Disabled", "無効", "已禁用"),
    ("Return to the game.", "ゲームに戻ります。", "继续游戏。"),
    ("This profile is locked to the campaign selected at launch.", "このセーブ先では起動時に選んだモードのみ使えます。", "此存档目录仅用于启动时选择的模式。"),
    ("Classic preview uses selected DS rules. Each campaign has its own saves.", "Classic は DS 版のルールの一部を再現します。セーブデータはモードごとに独立しています。", "Classic 预览采用部分 DS 版规则。两种模式的存档互相独立。"),
    ("DS changes the hero’s face, some portraits and icons. Campaign rules stay the same.", "DS 版の立ち絵とアイコンを一部使用します。ゲームのルールは変わりません。", "DS 美术替换主角面容、部分立绘和图标。游戏规则保持不变。"),
    ("Scale battle EXP for the protagonist, party and reserves.", "主人公と戦闘中の仲魔、ストックの仲魔が得る経験値の倍率です。", "调整主角、出战及后备仲魔获得的战斗经验倍率。"),
    ("Scale battle winnings. Shop prices and treasure stay the same.", "戦闘で得るマッカの倍率です。店の価格や宝箱の中身は変わりません。", "只调整战斗魔货奖励，商店价格与宝箱内容保持不变。"),
    ("Higher values improve 3D detail and increase GPU usage.", "値を上げると 3D 表示が精細になり、GPU の負荷が増えます。", "提高分辨率可以显示更多 3D 细节，也会增加 GPU 负担。"),
    ("Automatic uses fullscreen on Steam Deck or in Big Picture.", "自動では Steam Deck と Big Picture はフルスクリーンになります。", "自动模式下，Steam Deck 和 Big Picture 默认全屏。"),
    ("Only changes System Config. For game text, use a translation mod.", "システム設定の言語を変更します。ゲームの翻訳には MOD を使用してください。", "仅更改系统设置的语言。游戏正文请使用翻译模组。"),
    ("Adjust game audio. The new volume takes effect when you resume.", "ゲームに戻ると新しい音量が反映されます。", "回到游戏后使用新音量。"),
    ("Install, update or remove packs and choose which textures to use.", "パックの追加、更新、削除や使用するテクスチャの選択ができます。", "安装、更新或卸载贴图包，选择要使用的贴图分类。"),
    ("Select your untrimmed US .nds for Classic preview and DS artwork.", "Classic と DS 版イラスト用に、未トリムの北米版 .nds を選んでください。", "为 Classic 和 DS 版美术选择未裁剪的美版 .nds 文件。"),
    ("Choose your original US .nds in RecompLauncher Setup.", "RecompLauncher のセットアップで北米版 .nds を選んでください。", "在 RecompLauncher 的安装设置中选择美版 .nds 文件。"),
    ("SELECT REDUX GAME", "REDUX 版を選択", "选择 Redux 版游戏"),
    ("Choose your decrypted US copy. A opens a file or folder. B goes back.", "復号済みの北米版を選択してください。A で開く、B で戻る。", "请选择已解密的美版游戏。按 A 打开，按 B 返回。"),
    ("Choose the original US DS game. A opens a file or folder. B goes back.", "北米版の DS ゲームを選択してください。A で開く、B で戻る。", "请选择美版 DS 原版游戏。按 A 打开，按 B 返回。"),
    ("Cannot open this file. Choose another US copy.", "このファイルを開けません。別の北米版を選んでください。", "无法打开该文件，请选择正确的美版游戏。"),
    ("Safe mode", "セーフモード", "安全模式"),
    ("Restart without --safe-mode to use installed mods.", "インストールした MOD を使うには --safe-mode を外して再起動してください。", "去掉 --safe-mode 再启动游戏，即可使用已安装的模组。"),
    ("Switch to Redux", "Redux に切り替える", "切换到 Redux"),
    ("Use Redux artwork", "Redux のイラストを使用", "使用 Redux 美术"),
    ("Use Redux saves and artwork. Your Classic saves will stay separate.", "Redux のセーブデータとイラストを使用します。Classic のセーブデータは別に保持されます。", "使用 Redux 存档和美术。Classic 存档单独保留。"),
    ("Keep your current saves and use Redux artwork without the DS file.", "現在のセーブデータを維持し、DS ファイルなしで Redux のイラストを使用します。", "保留当前存档，使用 Redux 美术，无需 DS 文件。"),
    ("DS GAME REQUIRED", "DS 版が必要です", "需要 DS 版游戏"),
    ("Return to Launcher", "RecompLauncher に戻る", "返回 RecompLauncher"),
    ("SELECT DS GAME", "DS 版を選択", "选择 DS 版游戏"),
    ("DS file verified. Choose a campaign or artwork, then restart.", "DS 版を確認しました。モードかイラストを選んで再起動してください。", "DS 文件已验证。选择游戏模式或美术后重启。"),
    ("Yellow values apply on restart", "黄色の項目は再起動後に反映されます", "黄色选项在重启后生效"),
    ("DS artwork needs Vulkan.", "DS 版イラストには Vulkan が必要です。", "DS 版美术需要 Vulkan。"),
    ("Texture packs need Vulkan", "テクスチャパックには Vulkan が必要です。", "贴图包需要 Vulkan。"),
    ("Use a normal launch without --textures or a recording to manage packs.", "パックの管理には --textures と録画再生を使わずに起動してください。", "管理贴图包时，请正常启动游戏，关闭录像回放并移除 --textures 参数。"),
    ("TEXTURE PACKS", "テクスチャパック", "贴图包"),
    ("SELECT ZIP OR FOLDER", "ZIP またはフォルダーを選択", "选择 ZIP 或文件夹"),
    ("CHECKING TEXTURES", "テクスチャを確認中", "正在检查贴图"),
    ("UPDATE PACK?", "パックを更新しますか？", "更新贴图包？"),
    ("INSTALL PACK?", "パックを追加しますか？", "安装贴图包？"),
    ("REMOVE PACK?", "パックを削除しますか？", "卸载贴图包？"),
    ("PACK SETTINGS", "パック設定", "贴图包设置"),
    ("Install or update", "追加・更新", "安装或更新"),
    ("Cancel import", "読み込みを中止", "取消导入"),
    ("Install", "追加", "安装"),
    ("Keep installed", "削除しない", "保留"),
    ("Remove", "削除", "卸载"),
    ("Remove installed copy", "インストールしたパックを削除", "卸载已安装的副本"),
    ("Choose a Citra or Azahar ZIP or folder for Strange Journey Redux.", "本作の Citra または Azahar 用 ZIP かフォルダーを選んでください。", "选择适用于本作的 Citra 或 Azahar 贴图包 ZIP 或文件夹。"),
    ("{n} of {total} files selected. Open to choose categories or remove.", "{total} 個中 {n} 個を選択中。開くと分類の選択や削除ができます。", "已选择 {n}/{total} 个文件。打开可调整分类或卸载。"),
    ("Checking files ({n})", "ファイルを確認中（{n}）", "正在检查文件（{n}）"),
    ("Replace the installed copy and keep its category settings.", "分類の設定を引き継いで更新します。", "更新已安装的副本，保留原有分类设置。"),
    ("Enabling this pack will turn off the current one.", "このパックを有効にすると、現在のパックは無効になります。", "启用此包会关闭当前使用的贴图包。"),
    ("{n} textures. Both campaigns share the installation.", "テクスチャ {n} 個。両モードで共通です。", "共 {n} 张贴图。两种游戏模式共用这一份安装。"),
    ("Your original files and saves will stay untouched.", "元のファイルとセーブデータは残ります。", "原文件和存档都会保留。"),
    ("Only the installed copy will be removed.", "インストールしたコピーだけを削除します。", "仅移除已安装的副本。"),
    ("Enable this pack to use the selected categories.", "有効にすると選んだ分類を使用します。", "启用后使用已选分类。"),
    ("All categories are off.", "全ての分類がオフです。", "所有分类均已关闭。"),
    ("Indexed {keys}, loaded {decoded}. Matching files override DS artwork.", "登録 {keys}、読み込み済み {decoded}。同じ絵はこのパックが優先されます。", "已索引 {keys} 项，已加载 {decoded} 项。与 DS 美术冲突时优先使用此包。"),
    ("Expected Strange Journey (USA, BMTE) for --ds", "北米版 Strange Journey（BMTE）の .nds を選んでください。", "请选择美版 Strange Journey（BMTE）的 .nds 文件。"),
    ("Unsupported or incomplete BMTE image. Use the original untrimmed US .nds", "このファイルは使用できません。未トリムの北米版 .nds を選んでください。", "文件不完整或版本不受支持。请选择未裁剪的美版 .nds 文件。"),
    ("Texture folder has a different game ID. Select 00040000001CD200.", "別のゲーム用です。00040000001CD200 を選んでください。", "此贴图包属于其他游戏。请选择 00040000001CD200。"),
    ("No compatible Citra or Azahar PNGs found", "Citra または Azahar 用の PNG が見つかりません。", "未找到兼容 Citra 或 Azahar 的 PNG 贴图。"),
    ("Choose a texture ZIP or folder", "テクスチャの ZIP かフォルダーを選んでください。", "请选择贴图 ZIP 或文件夹。"),
    ("Missing texture pack parts. Keep all numbered ZIPs in one folder and select one.", "一部の ZIP がありません。同じフォルダーに全ての ZIP を置いてください。", "缺少分卷。请将所有带编号的 ZIP 放在同一文件夹，再任选一个。"),
    ("Texture packs changed on disk. Reopen the menu.", "パックが変更されました。メニューを開き直してください。", "磁盘上的贴图包已更改，请重新打开菜单。"),
    ("Select a pack outside the managed texture directory.", "管理フォルダーの外にあるパックを選んでください。", "请选择贴图管理目录以外的文件。"),
    ("Texture pack exceeds size limit", "パックの容量が上限を超えています。", "贴图包大小超出限制。"),
    ("Invalid ZIP entry", "ZIP に無効な項目があります。", "ZIP 中有无效条目。"),
    ("Inactive. Check installed files or resume and toggle with F7.", "未使用です。ファイルを確認するか、ゲームに戻り F7 で切り替えてください。", "未生效。请检查文件，或回到游戏按 F7 切换。"),
];

#[test]
fn changing_language_only_translates_host_strings() {
    let en = Language::new("unknown");
    let zh = Language::new(en.step(-1));
    let ja = Language::new(zh.step(-1));
    assert_eq!(en.label(), "English");
    assert_eq!(zh.text("Resume"), "继续游戏");
    assert_eq!(ja.text("Resume"), "再開");
    assert_eq!(zh.path("Resume"), "Resume");
    assert_eq!(ja.path("Volume"), "Volume");
    assert_eq!(ja.text("Active"), "使用中");
    assert_eq!(ja.path(i18n::MOD_USE_FOLDER), ja.text(i18n::MOD_USE_FOLDER));
    assert_ne!(zh.text(i18n::PACK_PORTRAITS), en.text(i18n::PACK_PORTRAITS));
}

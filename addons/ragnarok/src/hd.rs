//! 本包哪些英雄有高清帧（PPU）：ragnarok.dll 的表，init 时交给 hd_engine。一行的意思和 league_main/src/hd.rs、
//! tft/src/hd.rs 的一样（hd_engine src/hd.rs 的 Table）。

use hd_engine::Table;

/// 英雄 id、一个游戏像素几格、图的 .fanim（ragnarok/ 里的原样）。
///
/// 2026-11-22 整包放大到联盟英雄的个子（用户：「我发现女武神在格子里普遍偏小 不像英雄联盟那样」「放大到联盟大小」）：
/// 联盟英雄待机中位数 41.5 个游戏像素，本包原来 35，每个英雄的 PPU 除以 1.2（同样的像素画成 1.2 倍大，彼此的高矮不变）。
/// 下面注释里写的游戏像素是放大前的，乘 1.2 就是现在的。特效图（EFFECTS）不变：命中和范围按游戏里的距离走。
pub const HEROES: &[(&str, f32, &str)] = &[
    // 吕布（ragnarok_lubu）：Codex 画的 128 格原画就是高清帧，头发到脚底 66 格、翎子尖 73 格。原来 PPU 1.65（头顶 40），
    // 用户说比索尔高出不少，改成 1.94：同样的像素画成 85% 大，头顶 34、翎子 37.6 个游戏像素。1 倍帧由
    // tools/art/import_lubu.py 从高清帧缩出来，高清帧原样；他的特效图还是 1.65（下面 EFFECTS）。2026-11-21 换成 Codex 照动画
    // 第一季重画的两倍帧（assets/source/lubu/rebuild），PPU 都乘 2：身体 3.88、特效 3.3，个子不变
    ("ragnarok_lubu", 3.233, include_str!("../../../ragnarok/champions/ragnarok_lubu#anim.fanim")),
    // 索尔（ragnarok_thor）：同样是 Codex 的 128 格原画，头发到脚底 55 格、肩上雷槌顶 76 格；PPU 1.65，游戏里头顶 33、
    // 锤顶 46 个游戏像素（和缩过的吕布头顶齐平）。投锤的接锤单独一个标签 skill2_catch（锤子真飞回来才播）。
    // 2026-11-21 换成 Codex 照动画第一季重画的帧（assets/source/thor/rebuild，一格 256），他在格子里站高约 89 格，
    // PPU 2.67，游戏里还是 33 个游戏像素；特效图也按 2.67 出
    ("ragnarok_thor", 2.225, include_str!("../../../ragnarok/champions/ragnarok_thor#anim.fanim")),
    // 宙斯（ragnarok_zeus）：Codex 的 128 格原画，三种身体合在一张图里：老人（idle .. dead）头顶离脚底 51 格、膨胀（mu_*）
    // 67 格、阿陀磨须（ad_*）59 格，和索尔一样 PPU 1.65，游戏里 31 / 41 / 36 个游戏像素。站着、跑着、出手、挨打、倒下按身上
    // 的形态 buff 换成那种身体的帧（src/zeus.rs 的显示钩子），变身过程 expand / ult / revert 由数据播。
    // 2026-11-21 按两倍密度重出（tools/art/zeus_repixel.py），PPU 3.3，个子不变
    ("ragnarok_zeus", 2.75, include_str!("../../../ragnarok/champions/ragnarok_zeus#anim.fanim")),
    // 亚当（ragnarok_adam）：从 Codex 的原画按两倍密度重出的像素图（tools/art/adam_repixel.py：Codex 的版本发糊、
    // 描边断），一格 256、站高 108 格，PPU 3.3，游戏里还是 33 个游戏像素
    ("ragnarok_adam", 2.75, include_str!("../../../ragnarok/champions/ragnarok_adam#anim.fanim")),
    // 波塞冬（ragnarok_poseidon）：Codex 先交的 128 格站直约 58 格（PPU 1.65 是 35 个游戏像素），后来照重画那三个人的
    // 标准按两倍密度重画（assets/source/poseidon/rebuild，一格 256），PPU 3.3，个子不变
    ("ragnarok_poseidon", 2.75, include_str!("../../../ragnarok/champions/ragnarok_poseidon#anim.fanim")),
    // 佐佐木小次郎（ragnarok_kojiro）：Codex 直接按两倍密度画的（一格 256），站直 112 格，PPU 3.3，游戏里 34 个游戏像素；
    // 双刀待机、双刀普攻（niten_*）在同一张图里，二天岩流时 src/kojiro.rs 的显示钩子换上
    ("ragnarok_kojiro", 2.75, include_str!("../../../ragnarok/champions/ragnarok_kojiro#anim.fanim")),
    // 赫拉克勒斯（ragnarok_heracles）：Codex 直接按两倍密度画的，站直 121 格，PPU 3.3，游戏里 37 个游戏像素（大个子）；
    // 刻耳柏洛斯形态（c_*）在同一张图里，第十二御业以后 src/heracles.rs 的显示钩子换上
    ("ragnarok_heracles", 2.75, include_str!("../../../ragnarok/champions/ragnarok_heracles#anim.fanim")),
    // 开膛手杰克（ragnarok_jack）：Codex 直接按两倍密度画的，站直 115 格（连帽上的羽毛），PPU 3.3，35 个游戏像素
    ("ragnarok_jack", 2.75, include_str!("../../../ragnarok/champions/ragnarok_jack#anim.fanim")),
    // 雷电为右卫门（ragnarok_raiden）：Codex 直接按两倍密度画的，站直 123 格，PPU 3.3，37 个游戏像素（和赫拉克勒斯一样高）；
    // 肌肉解放的过渡 muscle_release 在同一张图里，数据在每条命第一次放八咫乌时播
    ("ragnarok_raiden", 2.75, include_str!("../../../ragnarok/champions/ragnarok_raiden#anim.fanim")),
    // 湿婆（ragnarok_shiva）：Codex 直接按两倍密度画的，站直 116 格，PPU 3.3，35 个游戏像素；轮回舞踊的燃烧形态（h_*）在同一张图里，
    // 变身以后 src/shiva.rs 的显示钩子换上
    ("ragnarok_shiva", 2.75, include_str!("../../../ragnarok/champions/ragnarok_shiva#anim.fanim")),
    // 释迦（ragnarok_buddha）：Codex 直接按两倍密度画的，站直 112 格（发髻），PPU 3.3，34 个游戏像素
    ("ragnarok_buddha", 2.75, include_str!("../../../ragnarok/champions/ragnarok_buddha#anim.fanim")),
    // 零福／波旬（ragnarok_zerofuku）：Codex 直接按两倍密度画的，零福站直 116 格、波旬连角 125 格，PPU 3.3，35 / 38 个游戏像素
    ("ragnarok_zerofuku", 2.75, include_str!("../../../ragnarok/champions/ragnarok_zerofuku#anim.fanim")),
    // 哈迪斯（ragnarok_hades）：Codex 直接按两倍密度画的，站直 115 格（立着的双叉枪尖到 159 格），一开始就按现在的 PPU 2.75 接，
    // 42 个游戏像素（枪尖 58）
    ("ragnarok_hades", 2.75, include_str!("../../../ragnarok/champions/ragnarok_hades#anim.fanim")),
    // 秦始皇（ragnarok_qin）：Codex 直接按两倍密度画的，站直 116 格，PPU 2.75，42 个游戏像素
    ("ragnarok_qin", 2.75, include_str!("../../../ragnarok/champions/ragnarok_qin#anim.fanim")),
    // 别西卜（ragnarok_beelzebub）：Codex 直接按两倍密度画的，站直 115 格，PPU 2.75，42 个游戏像素
    ("ragnarok_beelzebub", 2.75, include_str!("../../../ragnarok/champions/ragnarok_beelzebub#anim.fanim")),
    // 尼古拉·特斯拉（ragnarok_tesla）：Codex 直接按两倍密度画的机甲，站直 116 格，PPU 2.75，42 个游戏像素
    ("ragnarok_tesla", 2.75, include_str!("../../../ragnarok/champions/ragnarok_tesla#anim.fanim")),
    // 列奥尼达斯（ragnarok_leonidas）：Codex 直接按两倍密度画的，站直 115 格，PPU 2.75，42 个游戏像素；盾在 tools/art/leonidas_fix.py
    // 一律按同一个大小重贴过
    ("ragnarok_leonidas", 2.75, include_str!("../../../ragnarok/champions/ragnarok_leonidas#anim.fanim")),
    // 阿波罗（ragnarok_apollo）：Codex 直接按两倍密度画的，站直 116 格，PPU 2.75，42 个游戏像素；光弓和女神像在
    // tools/art/apollo_fix.py 一律按满的大小重贴过
    ("ragnarok_apollo", 2.75, include_str!("../../../ragnarok/champions/ragnarok_apollo#anim.fanim")),
    // 冲田总司、须佐之男、西蒙·海耶、洛基：Codex 交的是逻辑像素图集（Q 版像素画，人站直 56 格），tools/art/ragnarok_atlas.py 按两倍最近邻
    // 读进来（像素画只按整数倍放大），站直 112 格；PPU 8/3，42 个游戏像素，和别的终末英雄一样高
    ("ragnarok_okita", 2.667, include_str!("../../../ragnarok/champions/ragnarok_okita#anim.fanim")),
    ("ragnarok_susanoo", 2.667, include_str!("../../../ragnarok/champions/ragnarok_susanoo#anim.fanim")),
    ("ragnarok_simo", 2.667, include_str!("../../../ragnarok/champions/ragnarok_simo#anim.fanim")),
    ("ragnarok_loki", 2.667, include_str!("../../../ragnarok/champions/ragnarok_loki#anim.fanim")),
    // 坂田金时、奥丁（2026-11-27）：Codex 的逻辑像素图集，人画得比上一轮小一圈（站直 44、48 格），两倍最近邻读进来（金时先在原图上
    // 换成同一个头：tools/art/ragnarok_atlas_fix.py）。PPU 2.4：一个像素 0.83 个游戏像素（全包 0.73），金时连斧 37.5、奥丁连枪 44 个
    // 游戏像素。用户看了按 1.25 倍重出像素的那一版（「为什么你像素处理后质量这么差」），在 Codex 原样的三种 PPU 里选了 2.4
    ("ragnarok_kintoki", 2.4, include_str!("../../../ragnarok/champions/ragnarok_kintoki#anim.fanim")),
    ("ragnarok_odin", 2.4, include_str!("../../../ragnarok/champions/ragnarok_odin#anim.fanim")),
];

/// 英雄在高清帧画出来的地方的大小（1.0 = 1 倍帧的大小，不列就是 1.0）。
/// 2026-12-14 体型统一：赫拉克勒斯 / 湿婆 / 金时 / 杰克 / 别西卜 / 亚当待机原图偏矮（37-39 游戏像素，其余英雄 41-44），
/// 在战场按比例补齐到 41.2-42.8 游戏像素（赫拉克勒斯刻耳柏洛斯形态可达 51.9，贴合原作体格）。
pub const SIZES: &[(&str, f32)] = &[
    ("ragnarok_heracles", 1.15),
    ("ragnarok_shiva", 1.13),
    ("ragnarok_kintoki", 1.14),
    ("ragnarok_jack", 1.11),
    ("ragnarok_beelzebub", 1.10),
    ("ragnarok_adam", 1.07),
];

/// 身体随层数变大的英雄：本包没有。
pub const GROWTH: &[(&str, &str, f32)] = &[];

/// 身上有某个 buff 时画大一点的英雄（平滑过渡）：
/// 湿婆轮回舞踊原帧比常态略矮，放大 1.12 倍修复变身缩水；雷电解放肌肉、波旬破茧、宙斯阿陀磨须、冲田鬼子同步呈现体格/气场膨胀。
pub const FORMS: &[(&str, &[&str], f32, f32)] = &[
    ("ragnarok_shiva", &["ragnarok_shiva_tandava"], 1.12, 0.4),
    ("ragnarok_raiden", &["ragnarok_raiden_released"], 1.10, 0.5),
    ("ragnarok_zerofuku", &["ragnarok_zerofuku_hajun"], 1.06, 0.5),
    ("ragnarok_zeus", &["ragnarok_zeus_ad"], 1.06, 0.4),
    ("ragnarok_okita", &["ragnarok_okita_oni"], 1.06, 0.3),
];

/// 像英雄的图一样画高清的特效图：2026-12-14 全包 24 位英雄特效统一升级放大为 PPU 2.0 整数倍高清像素帧（并补全大招/技能专属特效）。
pub const EFFECTS: &[(&str, f32, &str)] = &[
    ("ragnarok_lubu_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_lubu_fx#anim.fanim")),
    ("ragnarok_thor_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_thor_fx#anim.fanim")),
    ("ragnarok_zeus_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_zeus_fx#anim.fanim")),
    ("ragnarok_adam_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_adam_fx#anim.fanim")),
    ("ragnarok_poseidon_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_poseidon_fx#anim.fanim")),
    ("ragnarok_kojiro_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_kojiro_fx#anim.fanim")),
    ("ragnarok_heracles_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_heracles_fx#anim.fanim")),
    ("ragnarok_jack_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_jack_fx#anim.fanim")),
    ("ragnarok_raiden_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_raiden_fx#anim.fanim")),
    ("ragnarok_shiva_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_shiva_fx#anim.fanim")),
    ("ragnarok_buddha_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_buddha_fx#anim.fanim")),
    ("ragnarok_zerofuku_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_zerofuku_fx#anim.fanim")),
    ("ragnarok_hades_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_hades_fx#anim.fanim")),
    ("ragnarok_qin_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_qin_fx#anim.fanim")),
    ("ragnarok_beelzebub_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_beelzebub_fx#anim.fanim")),
    ("ragnarok_tesla_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_tesla_fx#anim.fanim")),
    ("ragnarok_leonidas_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_leonidas_fx#anim.fanim")),
    ("ragnarok_apollo_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_apollo_fx#anim.fanim")),
    ("ragnarok_okita_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_okita_fx#anim.fanim")),
    ("ragnarok_susanoo_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_susanoo_fx#anim.fanim")),
    ("ragnarok_simo_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_simo_fx#anim.fanim")),
    ("ragnarok_loki_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_loki_fx#anim.fanim")),
    ("ragnarok_kintoki_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_kintoki_fx#anim.fanim")),
    ("ragnarok_odin_fx", 2.0, include_str!("../../../ragnarok/effects/ragnarok_odin_fx#anim.fanim")),
];

/// 画面节点画特效时缩成 1 / PPU 的特效：上面这张只当 view_effects 播，没有 buff 和弹道的画面，走普通的门就行。
pub const DRAWN_EFFECTS: &[&str] = &["ragnarok_lubu_fx", "ragnarok_thor_fx", "ragnarok_zeus_fx",
                                         "ragnarok_adam_fx", "ragnarok_poseidon_fx", "ragnarok_kojiro_fx",
                                         "ragnarok_heracles_fx", "ragnarok_jack_fx",
                                         "ragnarok_raiden_fx", "ragnarok_shiva_fx", "ragnarok_buddha_fx",
                                         "ragnarok_zerofuku_fx", "ragnarok_hades_fx", "ragnarok_qin_fx",
                                         "ragnarok_beelzebub_fx", "ragnarok_tesla_fx", "ragnarok_leonidas_fx",
                                         "ragnarok_apollo_fx", "ragnarok_okita_fx", "ragnarok_susanoo_fx",
                                         "ragnarok_simo_fx", "ragnarok_loki_fx", "ragnarok_kintoki_fx",
                                         "ragnarok_odin_fx"];

/// 界面上画 lo_ 帧的地方（选人卡片）缩小画的高个子英雄。
pub const UI_SIZES: &[(&str, f32)] = &[
    // 2026-11-22 整包放大 1.2 倍以后，这四个头顶到脚底 45-47 个游戏像素，选人卡（约 40 个游戏像素高）要挡住 6 像素以上的腿：
    // 照联盟的规矩（league_main/src/hd.rs 的 UI_SIZES，烈娜塔那次）缩到 39 / 身高，只缩选人卡和选中时的小框，百科和战场不缩
    ("ragnarok_heracles", 0.87),
    ("ragnarok_kojiro", 0.82),
    ("ragnarok_lubu", 0.85),
    ("ragnarok_raiden", 0.85),
];

/// 本包的表，ragnarok.dll 在 init 时交给 hd_engine（src/lib.rs）。
pub fn table() -> Table<'static> {
    Table {
        pack: "ragnarok",
        heroes: HEROES.to_vec(),
        sizes: SIZES.to_vec(),
        growth: GROWTH.to_vec(),
        forms: FORMS.iter().map(|&(id, buffs, size, secs)| (id, buffs.to_vec(), size, secs)).collect(),
        effects: EFFECTS.to_vec(),
        drawn_effects: DRAWN_EFFECTS.to_vec(),
        ui_sizes: UI_SIZES.to_vec(),
        full_effects: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hd_engine::hd::{checks, Heroes};

    #[test]
    fn heroes_are_found_by_id_and_resource_name() {
        let h = Heroes::of(&[&table()]);
        assert_eq!(h.list.len(), HEROES.len() + EFFECTS.len());
        for &(id, ..) in HEROES {
            assert_eq!(h.get(id).map(|x| x.id), Some(id));
            assert_eq!(h.of_name(&format!("asset/ragnarok/champions/{id}#anim")).map(|x| x.id), Some(id));
        }
        assert!(h.get("ragnarok_nobody").is_none());
        // 别的包的英雄在它们自己的表里
        assert!(h.get("league_yasuo").is_none());
        assert!(h.get("tft_powder").is_none());
        assert_eq!(h.packs, vec!["ragnarok"]);
    }

    #[test]
    fn every_registered_sheet_is_ppu_times_as_wide() {
        checks::every_registered_sheet_is_ppu_times_as_wide(&table());
    }

    #[test]
    fn every_registered_sheet_has_hd_tags_for_all_its_tags() {
        checks::every_registered_sheet_has_hd_tags_for_all_its_tags(&table());
    }

    #[test]
    fn ui_sizes_shrink_heroes_with_lo_frames() {
        checks::ui_sizes_shrink_heroes_with_lo_frames(&table());
    }

    #[test]
    fn effect_sheets_have_a_dense_idle() {
        checks::effect_sheets_have_a_dense_idle(&table());
    }

    #[test]
    fn every_row_is_one_of_the_packs_heroes_once() {
        checks::ids_are_the_packs_once(&table());
    }

    #[test]
    fn the_table_reaches_a_host_unchanged() {
        checks::the_table_goes_through_the_text_unchanged(&table());
    }
}

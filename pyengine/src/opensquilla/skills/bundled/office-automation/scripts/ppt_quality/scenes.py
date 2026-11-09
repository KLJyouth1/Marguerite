from __future__ import annotations

PAGE_TYPES = ["cover", "agenda", "section", "data", "comparison", "conclusion", "thanks"]

SCENES = {
    "academic_competition": {
        "palette": ["#17365D", "#2E75B6", "#F7F9FC", "#E67E22"],
        "title_font": "SimSun",
        "body_font": "Microsoft YaHei",
        "density": "medium_high",
        "narrative": ["问题与缺口", "方法与验证", "部署决策", "创新证据"],
        "layout_rules": [
            "一页一个结论式标题，图表必须标样本、单位、误差与来源",
            "方法使用公式编号和实验流程，数据页以基线增量为主",
            "创新点逐项映射证据，不以装饰替代实验",
        ],
        "page_types": PAGE_TYPES,
        "optional_pages": ["实验附录", "误判样本", "参考文献"],
    },
    "business_pitch": {
        "palette": ["#111827", "#6D5DFB", "#22C55E", "#FFFFFF"],
        "title_font": "SimSun",
        "body_font": "Microsoft YaHei",
        "density": "low",
        "narrative": ["痛点", "方案与演示", "市场与牵引力", "竞争与融资"],
        "layout_rules": [
            "每页只保留一个投资问题，大数字只配一条证据",
            "TAM 分层、留存与单位经济必须标时间、币种与口径",
            "竞品矩阵使用同维指标，预测用虚线而非实测色",
        ],
        "page_types": PAGE_TYPES,
        "optional_pages": ["融资用途", "产品演示", "单位经济模型"],
    },
    "government_enterprise": {
        "palette": ["#1F4E79", "#C00000", "#F2F2F2", "#595959"],
        "title_font": "SimSun",
        "body_font": "Microsoft YaHei",
        "density": "medium_high",
        "narrative": ["依据与目标", "进展与成效", "问题与风险", "下一步与请示"],
        "layout_rules": [
            "严格网格与中高密度，封面标单位、日期与密级",
            "数据固定统计期、口径和来源，完成率同时呈绝对量",
            "结论页写责任人、时限和待决策项，致谢改为请审议",
        ],
        "page_types": PAGE_TYPES,
        "optional_pages": ["政策依据", "风险清单", "责任矩阵"],
    },
    "teaching": {
        "palette": ["#FFFDF5", "#2563EB", "#F59E0B", "#16A34A"],
        "title_font": "SimSun",
        "body_font": "Microsoft YaHei",
        "density": "low_medium",
        "narrative": ["学习目标", "概念与示例", "练习与反馈", "总结与作业"],
        "layout_rules": [
            "一页一个知识点，章节页提出驱动问题而非只写编号",
            "正例与反例并排，图表附学生观察或操作任务",
            "结论页设置出门测，致谢页改为答疑与作业",
        ],
        "page_types": PAGE_TYPES,
        "optional_pages": ["课堂练习", "错例分析", "作业与评价量规"],
    },
    "product_launch": {
        "palette": ["#050505", "#0A84FF", "#B7FF2E", "#FAFAFA"],
        "title_font": "SimSun",
        "body_font": "Microsoft YaHei",
        "density": "very_low",
        "narrative": ["愿景与揭晓", "卖点与实机", "证据与价格", "上市行动"],
        "layout_rules": [
            "全屏产品主视觉与短标题，避免传统目录和密集卡片",
            "一次只呈现一项指标，脚注标测试条件、单位与基线",
            "对比优先上一代，同条件测量，结尾给价格、日期与入口",
        ],
        "page_types": PAGE_TYPES,
        "optional_pages": ["实机演示", "价格与套装", "购买入口"],
    },
    "project_retro": {
        "palette": ["#ECEFF1", "#263238", "#00897B", "#FFB300", "#D32F2F"],
        "title_font": "SimSun",
        "body_font": "Microsoft YaHei",
        "density": "medium",
        "narrative": ["目标与结果", "差距与过程", "根因与经验", "行动与责任"],
        "layout_rules": [
            "事实与判断分区，目标、实际和基线使用同一时间窗口",
            "时间轴、因果树和风险矩阵解释偏差，不归责个人",
            "结论形成 Keep/Stop/Start，并写责任人和期限",
        ],
        "page_types": PAGE_TYPES,
        "optional_pages": ["根因因果图", "风险矩阵", "行动跟踪表"],
    },
}

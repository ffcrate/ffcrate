use ffcrate::{ImageFit, Inline, InlineImage, Node, RichDocument, Size, TextBlock, TextStyle};

#[test]
fn markdown_round_trip_preserves_supported_structure_and_unicode() {
    let source = "## Смена **A42**\r\n\r\n\
        > *Проверить* текст с \\*символами\\* и [**ссылкой**](<guide (draft).md>).\r\n\r\n\
        - Check `a_b`.\r\n\
        3. Inspect ![Лист](sample.png)\r\n\r\n\
        ~~~rs\r\nlet sample = \"```\";\r\n~~~\r\n";
    let document = RichDocument::from_markdown(source);
    assert!(document.plain_text().contains("Смена A42"));
    assert!(
        document
            .plain_text()
            .contains("текст с *символами* и ссылкой")
    );
    assert!(document.items().iter().any(|item| matches!(item,
        Inline::Text { style, .. } if style.block == TextBlock::Heading(2))));
    assert!(document.items().iter().any(|item| matches!(item,
        Inline::Text { style, .. } if style.italic)));
    assert!(document.items().iter().any(|item| matches!(item,
        Inline::Link { destination, style, .. } if destination == "guide (draft).md"
            && style.bold == Some(true))));
    let exported = document.to_markdown();
    assert!(exported.contains("## Смена **A42**"));
    assert!(exported.contains("> *Проверить*"));
    assert!(exported.contains("3. Inspect ![Лист]"));
    assert!(exported.contains("````\nlet sample = \"```\";"));
    assert_eq!(RichDocument::from_markdown(&exported), document);
}

#[test]
fn markdown_images_resolve_explicitly_and_export_the_original_reference() {
    let source = r"![Press \[A\]](<manual/media/press A.png>)";
    let unresolved = RichDocument::from_markdown(source);
    assert!(matches!(&unresolved.items()[0], Inline::Image(image)
        if image.source.is_empty() && image.alt == "Press [A]"));
    let loaded = RichDocument::from_markdown_with_images(source, |url| {
        assert_eq!(url, "manual/media/press A.png");
        Some("/assets/press.png".into())
    });
    assert!(matches!(&loaded.items()[0], Inline::Image(image)
        if image.source == "/assets/press.png"));
    assert_eq!(loaded.to_markdown(), source);
    assert_eq!(unresolved.to_markdown(), source);
}

#[test]
fn rich_only_attributes_export_as_readable_markdown_and_html_is_inert() {
    let document = RichDocument::new()
        .text("<em>Example</em>\n1. Literal marker\n")
        .span(
            "styled",
            TextStyle {
                bold: Some(true),
                size: Some(39.0),
                ..Default::default()
            },
        )
        .text(" ")
        .widget(Node::pressable(), Size::new(100.0, 30.0), "Open status")
        .image(
            InlineImage::new("sample.png", Size::new(100.0, 60.0))
                .fit(ImageFit::Cover)
                .alt("Sheet"),
        );
    let encoded = document.to_markdown();
    assert!(encoded.contains(r"\<em\>Example\</em\>"));
    assert!(encoded.contains(r"1\. Literal marker"));
    assert!(encoded.contains("**styled** Open status![Sheet]"));
    assert_eq!(
        RichDocument::from_markdown(&encoded).plain_text(),
        document.plain_text()
    );
}

#[test]
fn adjacent_rich_spans_keep_their_markdown_emphasis() {
    let bold = TextStyle {
        bold: Some(true),
        ..Default::default()
    };
    let document = RichDocument::new()
        .span(
            "steel",
            TextStyle {
                size: Some(21.0),
                ..bold
            },
        )
        .span("blue", bold)
        .span(
            "finish",
            TextStyle {
                italic: true,
                ..Default::default()
            },
        );
    let output = document.to_markdown();
    assert_eq!(output, "**steelblue**_finish_");
    let restored = RichDocument::from_markdown(&output);
    assert_eq!(restored.plain_text(), document.plain_text());
    assert!(matches!(&restored.items()[0], Inline::Text { style, .. } if style.bold == Some(true)));
    assert!(matches!(&restored.items()[1], Inline::Text { style, .. } if style.italic));
}

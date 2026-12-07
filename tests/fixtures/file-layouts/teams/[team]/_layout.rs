use ffcrate::{Node, hooks::Scope, routing::LayoutMatch};

pub(super) fn layout(_cx: &mut Scope<'_>, route: LayoutMatch<'_>, outlet: Node) -> Node {
    assert!(route.param("tab").is_none());
    let team = route.param("team").unwrap();
    super::TEAM_BUILDS.with_borrow_mut(|builds| builds.push(team.into()));
    Node::column().child(format!("Team {team}")).child(outlet)
}

#![cfg(any(windows, target_os = "linux", target_os = "macos"))]

use ffcrate_db::{
    Connection, Param,
    query::{Column, Expr, Query, Table, count_all},
};

const JOBS: Table = Table::new("order\" log");
const ID: Column<i64> = JOBS.column("id");
const TITLE: Column<String> = JOBS.column("select");
const OWNER: Column<Option<i64>> = JOBS.column("owner");
const PEOPLE: Table = Table::new("people").alias("p");
const PERSON: Column<i64> = PEOPLE.column("id");
const NAME: Column<String> = PEOPLE.column("name");

fn jobs() -> Connection {
    let mut db = Connection::memory().unwrap();
    db.script(
        r#"
        CREATE TABLE people (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
        INSERT INTO people VALUES (8, 'Lea'), (9, 'Noah');
        CREATE TABLE "order"" log" (
            id INTEGER PRIMARY KEY,
            "select" TEXT UNIQUE NOT NULL DEFAULT 'new',
            owner INTEGER REFERENCES people
        );
        INSERT INTO "order"" log" VALUES (1, 'draft', 8), (2, 'printed', 8), (3, 'ready', NULL);
        "#,
    )
    .unwrap();
    db
}

#[test]
fn reusable_filters_and_projection_bind_values_in_sql_order() {
    let mut db = jobs();
    let title = "Quote's %_";
    db.apply(&JOBS.insert([ID.set(4), TITLE.set(title)]))
        .unwrap();
    let minimal_id = |minimum| ID.ge(minimum);
    let base = JOBS.query().filter(minimal_id(2)).order_by(ID.desc());
    let matching: Query<(String, i64, String)> = base
        .clone()
        .filter_if(Some(TITLE.contains("%_")))
        .limit(1)
        .select((Expr::from(String::from("job")).alias("kind"), ID, TITLE));
    let statement = matching.compile();
    assert!(statement.sql.contains(r#"FROM "order"" log""#));
    assert!(!statement.sql.contains(title));
    assert_eq!(
        statement.params,
        [
            Param::Text("job"),
            Param::Integer(2),
            Param::Text("%_"),
            Param::Integer(0),
            Param::Integer(1),
        ]
    );
    assert_eq!(
        db.fetch(&matching).unwrap(),
        [("job".into(), 4, title.into())]
    );
    assert_eq!(
        db.fetch(&base.clone().offset(1).select(ID)).unwrap(),
        [3, 2]
    );
    assert!(
        db.fetch(&base.filter(ID.in_values(Vec::<i64>::new())).select(ID))
            .unwrap()
            .is_empty()
    );
    let wrong_type: Column<bool> = JOBS.column("id");
    assert!(
        db.fetch(&JOBS.query().filter(ID.eq(4)).select(wrong_type))
            .is_err()
    );
}

#[test]
fn joins_and_subqueries_preserve_nulls_and_query_boundaries() {
    let mut db = jobs();
    let group_size = count_all();
    let repeated_owners = JOBS
        .query()
        .filter(OWNER.is_not_null())
        .group_by(OWNER)
        .having(group_size.gt(1))
        .select(OWNER);
    let repeated = JOBS
        .query()
        .inner_join(PEOPLE, OWNER.eq(PERSON.nullable()))
        .filter(OWNER.in_query(repeated_owners))
        .distinct()
        .select(NAME);
    assert_eq!(db.fetch(&repeated).unwrap(), ["Lea"]);

    let latest = JOBS
        .query()
        .order_by(ID.desc())
        .limit(2)
        .select((ID.alias("job id"), OWNER))
        .subquery("latest");
    let job_id = latest.column::<i64>("job id");
    let owner = latest.column::<Option<i64>>("owner");
    let has_job = JOBS.query().filter(OWNER.eq(PERSON.nullable())).exists();
    let page = latest
        .query()
        .left_join(PEOPLE, owner.eq(PERSON.nullable()).and(has_job))
        .order_by(job_id.asc())
        .select((job_id, NAME.alias("person").nullable()));
    assert_eq!(
        db.fetch(&page).unwrap(),
        [(2, Some("Lea".into())), (3, None)]
    );
    assert!(db.fetch(&page.filter(job_id.eq(1))).unwrap().is_empty());
}

#[test]
fn commands_bind_assignments_and_participate_in_the_same_transaction() {
    let mut db = jobs();
    let insert = JOBS.insert([]);
    let update = JOBS.update(ID.eq(4), [TITLE.set("done"), OWNER.set(Some(9))]);
    let invalid = JOBS.insert([TITLE.set("draft")]);
    assert!(
        db.transaction(|db| {
            db.apply(&insert)?;
            db.apply(&update)?;
            db.apply(&invalid)?;
            Ok(())
        })
        .is_err()
    );
    let record = JOBS.query().filter(ID.eq(4)).select((TITLE, OWNER));
    assert!(db.fetch(&record).unwrap().is_empty());
    db.transaction(|db| {
        db.apply(&insert)?;
        db.apply(&update)?;
        Ok(())
    })
    .unwrap();
    assert_eq!(db.fetch(&record).unwrap(), [("done".into(), Some(9))]);
    assert_eq!(
        db.apply(&JOBS.delete(ID.eq(4).and(OWNER.eq(Some(9)))))
            .unwrap(),
        1
    );
    assert!(db.fetch(&record).unwrap().is_empty());
    assert!(JOBS.insert([NAME.set("another table")]).compile().is_err());
    assert!(JOBS.alias("job").insert([]).compile().is_err());
    assert!(JOBS.update(ID.eq(1), []).compile().is_err());
    assert!(
        JOBS.insert([TITLE.set("a"), TITLE.set("b")])
            .compile()
            .is_err()
    );
}

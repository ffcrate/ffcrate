use alloc::{collections::BTreeMap, rc::Rc};
use core::{
    any::{Any, TypeId, type_name},
    fmt,
};

/// Typed bindings owned by an application, request or a child view scope.
/// Cloning shares instances. Changes to a cloned scope use copy-on-write.
#[derive(Clone, Default)]
pub struct Services(Rc<Bindings>);

#[derive(Clone, Default)]
struct Bindings {
    parent: Option<Services>,
    entries: BTreeMap<TypeId, Rc<dyn Any>>,
}

impl PartialEq for Services {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Services {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingService {
    pub type_name: &'static str,
}

impl fmt::Display for MissingService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "no service registered for {}", self.type_name)
    }
}

impl core::error::Error for MissingService {}

impl Services {
    pub fn new() -> Self {
        Self::default()
    }

    /// Inherit the parent bindings and allow local overrides.
    pub fn scope(&self) -> Self {
        Self(Rc::new(Bindings {
            parent: Some(self.clone()),
            entries: BTreeMap::new(),
        }))
    }

    /// Register under a concrete type or a trait object, such as `dyn ReportSource`.
    pub fn insert<T: ?Sized + 'static>(&mut self, service: Rc<T>) {
        Rc::make_mut(&mut self.0)
            .entries
            .insert(TypeId::of::<T>(), Rc::new(service));
    }

    pub fn with<T: ?Sized + 'static>(mut self, service: Rc<T>) -> Self {
        self.insert(service);
        self
    }

    pub fn get<T: ?Sized + 'static>(&self) -> Option<Rc<T>> {
        let kind = TypeId::of::<T>();
        let mut scope = Some(self);
        while let Some(services) = scope {
            if let Some(service) = services.0.entries.get(&kind) {
                return service.downcast_ref::<Rc<T>>().cloned();
            }
            scope = services.0.parent.as_ref();
        }
        None
    }

    pub fn require<T: ?Sized + 'static>(&self) -> Result<Rc<T>, MissingService> {
        self.get().ok_or(MissingService {
            type_name: type_name::<T>(),
        })
    }

    /// Supply a service explicitly to a constructor at the composition root.
    pub fn inject<T: ?Sized + 'static, R>(
        &self,
        construct: impl FnOnce(Rc<T>) -> R,
    ) -> Result<R, MissingService> {
        self.require().map(construct)
    }
}

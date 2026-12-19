use super::EditResult;
use bevy::android::ANDROID_APP;
use jni::{
    Env, JavaVM,
    errors::{Error, Result},
    objects::{Global, JString, Reference},
};

jni::bind_java_type! {
    Activity => "android.app.Activity",
    methods { fn get_class_loader() -> JClassLoader }
}

jni::bind_java_type! {
    TextDialog => "sc.ui.TextDialog",
    type_map { Activity => "android.app.Activity" },
    hooks {
        load_class = |env, _loader, _initialize| {
            let loader = with_activity(env, |env, activity| activity.get_class_loader(env))?;
            let name = JString::new(env, "sc.ui.TextDialog")?;
            loader.load_class(env, &name)
        }
    },
    methods {
        static fn open(activity: Activity, label: JString, value: JString, password: bool, ok: JString) -> bool,
        static fn take() -> JObject,
        static fn dismiss(activity: Activity),
        static fn copy_text(activity: Activity, text: JString),
    }
}

fn with_activity<'a, T>(
    env: &mut Env<'a>,
    f: impl FnOnce(&mut Env<'a>, &Activity) -> Result<T>,
) -> Result<T> {
    let app = ANDROID_APP.get().ok_or(Error::NullPtr("AndroidApp"))?;
    let raw = app.activity_as_ptr().cast();
    // AndroidApp owns the global reference. Borrow it for this call only.
    let activity = unsafe { env.as_cast_raw::<Global<Activity>>(&raw)? };
    f(env, activity.as_ref())
}

fn call<T>(f: impl FnOnce(&mut Env) -> Result<T>) -> Option<T> {
    let app = ANDROID_APP.get()?;
    // The process VM outlives the activity and the attached callback.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(f)
        .inspect_err(|err| bevy::log::error!("Text input failed: {err}"))
        .ok()
}

pub fn open(label: &str, value: &str, password: bool, ok: &str, _: &str) -> bool {
    call(|env| {
        let label = JString::new(env, label)?;
        let value = JString::new(env, value)?;
        let ok = JString::new(env, ok)?;
        with_activity(env, |env, activity| {
            TextDialog::open(env, activity, &label, &value, password, &ok)
        })
    }) == Some(true)
}

pub fn take() -> Option<EditResult> {
    call(|env| {
        let result = TextDialog::take(env)?;
        if result.is_null() {
            return Ok(None);
        }
        let result = if let Ok(text) = env.cast_local::<JString>(result) {
            EditResult::Commit(text.try_to_string(env)?)
        } else {
            EditResult::Cancel
        };
        Ok(Some(result))
    })
    .unwrap_or_else(|| {
        dismiss();
        Some(EditResult::Cancel)
    })
}

pub fn dismiss() {
    call(|env| with_activity(env, |env, activity| TextDialog::dismiss(env, activity)));
}

pub fn copy_text(text: &str) -> bool {
    call(|env| {
        let value = JString::new(env, text)?;
        with_activity(env, |env, activity| TextDialog::copy_text(env, activity, &value))
    })
    .is_some()
}

use tauri::{AppHandle, Manager};

#[tauri::command]
pub async fn cancel_operation(app: AppHandle) -> Result<(), String> {
    app.state::<crate::operations::Operations>().cancel_all();
    Ok(())
}

#[tauri::command]
pub async fn cancel_operation_by_id(app: AppHandle, id: String) -> Result<(), String> {
    let ops = app.state::<crate::operations::Operations>();
    ops.cancel(&id);
    Ok(())
}

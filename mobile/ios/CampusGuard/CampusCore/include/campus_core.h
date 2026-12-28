#ifndef CAMPUS_CORE_H
#define CAMPUS_CORE_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/// 初始化共享核心并指定应用私有数据目录（iOS Documents）
void cg_init(const char *data_dir);

/// 统一 JSON 调用入口；返回新分配的 C 字符串，调用方负责用 cg_free 释放
char *cg_call(const char *method, const char *payload);

void cg_free(char *ptr);

#ifdef __cplusplus
}
#endif

#endif /* CAMPUS_CORE_H */

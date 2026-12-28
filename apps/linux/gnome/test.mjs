//! 生产扩展的无桌面协议测试；GJS/真实桌面仍需单独验收。
await import('./tests/protocol.mjs');
await import('./tests/focus.mjs');
await import('./tests/geometry.mjs');
await import('./tests/surface.mjs');
await import('./tests/service.mjs');

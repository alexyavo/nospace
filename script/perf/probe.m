// macOS probes used by measure.py. No AX window reads in the timed path.
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <libproc.h>
#import <sys/resource.h>
#import <mach/mach_time.h>

extern AXError _AXUIElementGetWindow(AXUIElementRef, CGWindowID *);

// The Python host does not pump AppKit's run loop, so NSWorkspace's frontmost app
// can stay cached. This synchronous query avoids that cache in the external probe.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
int perf_frontmost(void) {
    ProcessSerialNumber psn={0,0}; pid_t pid=0;
    return GetFrontProcess(&psn)==noErr && GetProcessPID(&psn,&pid)==noErr ? pid : 0;
}
#pragma clang diagnostic pop

static AXUIElementRef directWindows[2];
static pid_t directPid;
int perf_prepare_direct(int pid, const uint32_t *ids) {
    for (int i=0; i<2; i++) { if (directWindows[i]) CFRelease(directWindows[i]); directWindows[i]=NULL; }
    AXUIElementRef app=AXUIElementCreateApplication(pid);
    CFArrayRef windows=NULL;
    AXError err=AXUIElementCopyAttributeValue(app,kAXWindowsAttribute,(CFTypeRef *)&windows);
    CFRelease(app);
    if (err!=kAXErrorSuccess || !windows) return -1;
    for (CFIndex i=0; i<CFArrayGetCount(windows); i++) {
        AXUIElementRef window=(AXUIElementRef)CFArrayGetValueAtIndex(windows,i);
        CGWindowID wid=0; _AXUIElementGetWindow(window,&wid);
        for (int j=0; j<2; j++) if (wid==ids[j]) directWindows[j]=(AXUIElementRef)CFRetain(window);
    }
    CFRelease(windows); directPid=pid;
    return directWindows[0] && directWindows[1] ? 0 : -1;
}
// Lower-bound experiment: already-sized windows, no manager or menu work.
int perf_direct_switch(int target, const double *points) {
    for (int i=0; i<2; i++) {
        int j=i==0 ? target : 1-target;
        CGPoint point=CGPointMake(points[j*2],points[j*2+1]);
        AXValueRef value=AXValueCreate(kAXValueCGPointType,&point);
        AXError err=AXUIElementSetAttributeValue(directWindows[j],kAXPositionAttribute,value);
        CFRelease(value); if (err!=kAXErrorSuccess) return err;
    }
    AXUIElementSetAttributeValue(directWindows[target],kAXMainAttribute,kCFBooleanTrue);
    AXUIElementPerformAction(directWindows[target],kAXRaiseAction);
    @autoreleasepool { [[NSRunningApplication runningApplicationWithProcessIdentifier:directPid] activateWithOptions:NSApplicationActivateIgnoringOtherApps]; }
    return 0;
}

// A confirmation after the geometry measurement, not an AX poll in its timed loop.
uint32_t perf_focused_window(void) {
    pid_t pid=perf_frontmost(); if (!pid) return 0;
    AXUIElementRef app=AXUIElementCreateApplication(pid);
    CFTypeRef window = NULL;
    CGWindowID wid = 0;
    if (AXUIElementCopyAttributeValue(app, kAXFocusedWindowAttribute, &window) == kAXErrorSuccess && window) {
        _AXUIElementGetWindow((AXUIElementRef)window, &wid);
    }
    if (window) CFRelease(window);
    CFRelease(app);
    return wid;
}
void perf_focus_details(int *out) {
    for (int i=0; i<8; i++) out[i]=-1;
    AXUIElementRef system=AXUIElementCreateSystemWide(); CFTypeRef app=NULL,window=NULL;
    out[0]=AXUIElementCopyAttributeValue(system,kAXFocusedApplicationAttribute,&app);
    if (out[0]==kAXErrorSuccess && app) {
        AXUIElementGetPid((AXUIElementRef)app,(pid_t *)&out[1]);
        out[2]=AXUIElementCopyAttributeValue((AXUIElementRef)app,kAXFocusedWindowAttribute,&window);
        if (window) {
            CGWindowID wid=0;out[3]=_AXUIElementGetWindow((AXUIElementRef)window,&wid);out[4]=wid;
            CFRelease(window);window=NULL;
        }
        out[5]=AXUIElementCopyAttributeValue((AXUIElementRef)app,kAXMainWindowAttribute,&window);
        if (window) { CGWindowID wid=0;_AXUIElementGetWindow((AXUIElementRef)window,&wid);out[6]=wid;CFRelease(window); }
        CFRelease(app);
    }
    CFRelease(system);
    out[7]=perf_frontmost();
}

int perf_permissions(void) {
    return (AXIsProcessTrusted() ? 1 : 0) | (CGPreflightPostEventAccess() ? 2 : 0);
}
int perf_stats(int pid, double *out) {
    struct rusage_info_v4 r = {0};
    if (proc_pid_rusage(pid, RUSAGE_INFO_V4, (rusage_info_t *)&r) != 0) return -1;
    mach_timebase_info_data_t tb; mach_timebase_info(&tb);
    double secondsPerTick = (double)tb.numer / tb.denom / 1e9;
    out[0] = (double)r.ri_user_time * secondsPerTick;
    out[1] = (double)r.ri_system_time * secondsPerTick;
    out[2] = r.ri_phys_footprint;
    out[3] = r.ri_resident_size;
    out[4] = r.ri_interrupt_wkups;
    out[5] = r.ri_diskio_byteswritten;
    struct proc_taskinfo t = {0};
    proc_pidinfo(pid, PROC_PIDTASKINFO, 0, &t, sizeof(t));
    out[6] = t.pti_threadnum;
    return 0;
}
int perf_rects(const uint32_t *ids, int count, double *out) {
    @autoreleasepool {
        // Query only the requested windows, not every window owned by every app.
        const void **raw = calloc(count, sizeof(void *));
        for (int i = 0; i < count; i++) raw[i] = (void *)(uintptr_t)ids[i];
        CFArrayRef wanted = CFArrayCreate(NULL, raw, count, NULL);
        free(raw);
        NSArray *rows = CFBridgingRelease(CGWindowListCreateDescriptionFromArray(wanted));
        CFRelease(wanted);
        for (int i = 0; i < count * 4; i++) out[i] = NAN;
        int found = 0;
        for (NSDictionary *row in rows) {
            uint32_t wid = [row[(id)kCGWindowNumber] unsignedIntValue];
            for (int i = 0; i < count; i++) {
                if (ids[i] != wid) continue;
                CGRect r;
                if (!CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)row[(id)kCGWindowBounds], &r)) continue;
                out[i*4] = r.origin.x; out[i*4+1] = r.origin.y;
                out[i*4+2] = r.size.width; out[i*4+3] = r.size.height;
                found++;
            }
        }
        return found;
    }
}
void perf_key(int key, int down) {
    CGEventRef e = CGEventCreateKeyboardEvent(NULL, (CGKeyCode)key, down);
    CGEventSetFlags(e, kCGEventFlagMaskAlternate);
    CGEventPost(kCGHIDEventTap, e);
    CFRelease(e);
}
void perf_cursor(double *out) {
    CGEventRef e = CGEventCreate(NULL); CGPoint p = CGEventGetLocation(e); CFRelease(e);
    out[0] = p.x; out[1] = p.y;
}
void perf_restore_cursor(double x, double y) { CGWarpMouseCursorPosition(CGPointMake(x,y)); }

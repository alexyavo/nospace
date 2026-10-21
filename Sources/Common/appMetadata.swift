// nospace is a fork of AeroSpace. It must not clash with AeroSpace.app: bundle id, socket, config, login item
public let stableAeroSpaceAppId: String = "alexyavo.nospace"
#if DEBUG
    public let aeroSpaceAppId: String = "alexyavo.nospace.debug"
    public let aeroSpaceAppName: String = "nospace-Debug"
#else
    public let aeroSpaceAppId: String = stableAeroSpaceAppId
    public let aeroSpaceAppName: String = "nospace"
#endif

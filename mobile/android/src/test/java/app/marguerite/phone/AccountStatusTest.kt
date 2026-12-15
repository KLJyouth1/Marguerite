package app.marguerite.phone

import app.marguerite.phone.ui.CloudTone
import app.marguerite.phone.ui.cloudStatusCopy
import app.marguerite.phone.ui.desktopStatusCopy
import app.marguerite.phone.ui.dualDeviceCopy
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AccountStatusTest {
    private fun identity(verified: Long = 1L) = AccountIdentity(
        userId = "user-1",
        email = "user@example.test",
        emailVerifiedAtMs = verified,
        memberships = listOf(OrgMembership("org-1", "owner", "测试组织", "personal")),
        selectedOrgId = "org-1",
    )

    @Test fun fourCloudDesktopCombinationsKeepSeparateBadgesAndActions() {
        val online = CloudStatus(CloudPhase.ONLINE, identity = identity())
        val offline = CloudStatus(CloudPhase.OFFLINE_CACHED, identity = identity())
        data class Combination(
            val cloud: CloudStatus,
            val paired: Boolean,
            val cloudBadge: String,
            val desktopBadge: String,
        )
        val combinations = listOf(
            Combination(online, false, "官网在线", "桌面未配对"),
            Combination(online, true, "官网在线", "桌面已配对"),
            Combination(offline, true, "云端离线", "桌面已配对"),
            Combination(offline, false, "云端离线", "桌面未配对"),
        )
        combinations.forEach { (cloud, paired, cloudBadge, desktopBadge) ->
            val copy = dualDeviceCopy(cloud, paired, desktopNeedsReauth = false)
            assertEquals(cloudBadge, copy.cloud.badge)
            assertEquals(desktopBadge, copy.desktop.badge)
            assertEquals(paired, copy.desktop.badge == "桌面已配对")
            assertTrue(cloud.localDataUsable)
            assertTrue(copy.cloud.detail.isNotBlank())
        }
    }

    @Test fun ac7FourStatesAreCloudOnlyDesktopOnlyBothAndDesktopReauth() {
        val online = CloudStatus(CloudPhase.ONLINE, identity = identity())
        val local = CloudStatus()

        val cloudOnly = dualDeviceCopy(online, desktopPaired = false, desktopNeedsReauth = false)
        assertEquals("官网在线", cloudOnly.cloud.badge)
        assertEquals("桌面未配对", cloudOnly.desktop.badge)

        val desktopOnly = dualDeviceCopy(local, desktopPaired = true, desktopNeedsReauth = false)
        assertEquals("本机模式", desktopOnly.cloud.badge)
        assertEquals("桌面已配对", desktopOnly.desktop.badge)

        val both = dualDeviceCopy(online, desktopPaired = true, desktopNeedsReauth = false)
        assertEquals("官网在线", both.cloud.badge)
        assertEquals("桌面已配对", both.desktop.badge)

        val desktopInvalid = dualDeviceCopy(
            online,
            desktopPaired = false,
            desktopNeedsReauth = true,
            desktopNotice = "桌面配对凭据已失效，请重新配对；官网登录状态不受影响。",
        )
        assertEquals("官网在线", desktopInvalid.cloud.badge)
        assertEquals("桌面凭据失效", desktopInvalid.desktop.badge)
        assertTrue(desktopInvalid.desktop.needsReauth)
    }

    @Test fun desktopExpiredTokenIsNotReportedAsPaidCloudOrFreshConnection() {
        val copy = desktopStatusCopy(
            paired = false,
            needsReauth = true,
            notice = "桌面配对凭据已失效，请重新配对；官网登录状态不受影响。",
        )
        assertEquals("桌面凭据失效", copy.badge)
        assertTrue(copy.needsReauth)
        assertEquals(CloudTone.OFF, copy.tone)
        assertTrue(copy.detail.contains("官网登录状态不受影响"))
        assertFalse(copy.detail.contains("桌面已连接"))

        val pairedWithoutReadback = desktopStatusCopy(true, false, lastSyncMs = 0L)
        assertEquals("桌面已配对", pairedWithoutReadback.badge)
        assertTrue(pairedWithoutReadback.detail.contains("尚未成功回读"))
    }

    @Test fun loginFailuresMapToSpecificHelpAndNeverBlockLocalData() {
        val invalid = cloudStatusCopy(CloudStatus(
            phase = CloudPhase.LOCAL_ONLY,
            failure = CloudFailure.INVALID_CREDENTIALS,
            message = CloudErrors.message(CloudFailure.INVALID_CREDENTIALS),
        ))
        assertTrue(invalid.showLoginForm)
        assertTrue(invalid.detail.contains("邮箱或密码不正确"))

        val unverified = cloudStatusCopy(CloudStatus(
            phase = CloudPhase.LOCAL_ONLY,
            failure = CloudFailure.EMAIL_NOT_VERIFIED,
            message = CloudErrors.message(CloudFailure.EMAIL_NOT_VERIFIED),
        ))
        assertTrue(unverified.showLoginForm)
        assertTrue(unverified.showEmailVerificationHelp)
        assertTrue(unverified.detail.contains("邮箱尚未验证"))

        val limited = cloudStatusCopy(CloudStatus(
            phase = CloudPhase.LOCAL_ONLY,
            failure = CloudFailure.RATE_LIMITED,
            httpStatus = 429,
            message = CloudErrors.message(CloudFailure.RATE_LIMITED),
        ))
        assertTrue(limited.showLoginForm)
        assertTrue(limited.detail.contains("过于频繁"))

        val network = cloudStatusCopy(CloudStatus(
            phase = CloudPhase.OFFLINE_CACHED,
            failure = CloudFailure.NETWORK,
            identity = identity(),
            message = CloudErrors.message(CloudFailure.NETWORK),
        ))
        assertFalse(network.showLoginForm)
        assertTrue(network.canRefresh)
        assertTrue(network.detail.contains("离线"))
        assertTrue(network.pendingLocalChanges == 0)
    }

    @Test fun expiredRevokedAndStorageRepairOfferOnlyCloudReconnection() {
        val expired = cloudStatusCopy(CloudStatus(
            phase = CloudPhase.CLOUD_EXPIRED,
            failure = CloudFailure.REAUTH_REQUIRED,
            identity = identity(),
        ))
        assertTrue(expired.showLoginForm)
        assertTrue(expired.title.contains("过期"))
        assertTrue(expired.canRepair.not())

        val revoked = cloudStatusCopy(CloudStatus(
            phase = CloudPhase.REVOKED,
            failure = CloudFailure.REVOKED,
            identity = identity(),
        ))
        assertTrue(revoked.showLoginForm)
        assertTrue(revoked.detail.contains("吊销"))

        val storage = cloudStatusCopy(CloudStatus(
            phase = CloudPhase.CLOUD_EXPIRED,
            failure = CloudFailure.STORAGE,
            identity = identity(),
            recoveryRequired = true,
        ))
        assertTrue(storage.canRepair)
        assertTrue(storage.showLoginForm)
    }

    @Test fun cachedEntitlementTimestampAndPendingChangesAreNotClaimedFreshOrSynced() {
        val snapshot = CachedCloudSnapshot(
            schema = CachedCloudSnapshot.SCHEMA,
            site = "https://account.example.test",
            userId = "user-1",
            orgId = "org-1",
            kind = "entitlement",
            fetchedAtMs = 1234L,
            payload = org.json.JSONObject().put("entitlement", org.json.JSONObject()),
        )
        val copy = cloudStatusCopy(CloudStatus(
            phase = CloudPhase.OFFLINE_CACHED,
            identity = identity(),
            entitlement = snapshot,
            pendingLocalChanges = 3,
        ))
        assertEquals(1234L, copy.entitlementFetchedAtMs)
        assertEquals(3, copy.pendingLocalChanges)
        assertTrue(copy.canRefresh)
    }
}
